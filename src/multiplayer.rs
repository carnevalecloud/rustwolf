//! Experimental host-driven LAN replication and remote interactions.
use std::{collections::HashMap, io::ErrorKind, net::{SocketAddr,UdpSocket}, time::{Duration,Instant}};
const MAGIC: &[u8;4]=b"RW01";
const LIMIT: usize=8;
const WORLD_MAGIC: &[u8;4]=b"RW05";
const BATCH: usize=48;
const BONUSES:[crate::game::Bonus;15]=[crate::game::Bonus::Alpo,crate::game::Bonus::Key1,crate::game::Bonus::Key2,crate::game::Bonus::Food,crate::game::Bonus::FirstAid,crate::game::Bonus::Clip,crate::game::Bonus::MachineGun,crate::game::Bonus::ChainGun,crate::game::Bonus::Cross,crate::game::Bonus::Chalice,crate::game::Bonus::Bible,crate::game::Bonus::Crown,crate::game::Bonus::FullHeal,crate::game::Bonus::Gibs,crate::game::Bonus::Clip2];
use crate::game::{Level,DoorAction,Blocker};
fn world_packet(map:u32,kind:u8,start:usize,records:&[[i32;5]])->Vec<u8>{
    let mut b=Vec::with_capacity(13+records.len()*20);
    b.extend_from_slice(WORLD_MAGIC);b.extend_from_slice(&map.to_le_bytes());
    b.push(kind);b.extend_from_slice(&(start as u32).to_le_bytes());
    for r in records{for n in r{b.extend_from_slice(&n.to_le_bytes());}}
    b
}
fn apply_world(l:&mut Level,b:&[u8]){
    if b.len()<13 || &b[..4]!=WORLD_MAGIC || (b.len()-13)%20!=0 || (b.len()-13)/20>BATCH{return;}
    let num=|i:usize|i32::from_le_bytes(b[i..i+4].try_into().unwrap());
    if num(4) as usize!=l.mapnum{return;}
    let start=num(9) as usize;
    let (w,h)=(l.width() as i32,l.height() as i32);
    for (i,r) in b[13..].chunks_exact(20).enumerate(){
        let Some(idx)=start.checked_add(i) else{return};
        let n=|j:usize|i32::from_le_bytes(r[j*4..j*4+4].try_into().unwrap());
        match b[8]{
            0=>{
                let Some(d)=l.doors.get_mut(idx) else{continue};
                let action=match n(0){0=>DoorAction::Open,1=>DoorAction::Closed,2=>DoorAction::Opening,3=>DoorAction::Closing,_=>continue};
                if !(0..=65535).contains(&n(1)){continue;}
                d.action=action;d.position=n(1);d.ticcount=n(2).clamp(0,300);
                let (x,y)=(d.tilex,d.tiley);
                if matches!(l.actorat[x][y],Blocker::None|Blocker::Door(_)){
                    l.actorat[x][y]=if action==DoorAction::Open{Blocker::None}else{Blocker::Door(idx)};
                }
            }
            1=>{
                if n(0)<0 || n(0) as usize>=crate::states::STATES.len() || n(1)<0 || n(2)<0 || n(1)>>16>=w || n(2)>>16>=h || !(0..=8).contains(&n(3)){continue;}
                let Some(a)=l.actors.get_mut(idx) else{continue};
                if !(0..=511).contains(&n(4)){continue;}
                a.state=n(0);a.x=n(1);a.y=n(2);a.dir=n(3) as u8;a.removed=n(4)&256!=0;a.flags=n(4) as u8;
                a.tilex=a.x>>16;a.tiley=a.y>>16;
            }
            2=>{
                if idx>=4096 || n(0)<0 || n(0)>1 || n(1)<0 || n(1)>1024 || n(2)<0 || n(2)>=w || n(3)<0 || n(3)>=h || n(4)< -1 || n(4)>=BONUSES.len() as i32{continue;}
                let s=crate::game::Static{removed:n(0)!=0,shapenum:n(1) as usize,tilex:n(2) as usize,tiley:n(3) as usize,bonus:if n(4)<0{None}else{Some(BONUSES[n(4) as usize])}};
                // Fill gaps with invisible placeholders if UDP batches arrive out of order.
                if idx>=l.statics.len(){l.statics.resize(idx+1,crate::game::Static{removed:true,shapenum:0,tilex:0,tiley:0,bonus:None});}
                l.statics[idx]=s;
            }
            _=>return,
        }
    }
}
fn world_packets(l:&Level)->Vec<Vec<u8>>{
    let mut out=Vec::new();
    let doors:Vec<_>=l.doors.iter().map(|d|[match d.action{DoorAction::Open=>0,DoorAction::Closed=>1,DoorAction::Opening=>2,DoorAction::Closing=>3},d.position,d.ticcount,0,0]).collect();
    let actors:Vec<_>=l.actors.iter().map(|a|[a.state,a.x,a.y,a.dir as i32,a.flags as i32|((a.removed as i32)<<8)]).collect();
    let statics:Vec<_>=l.statics.iter().map(|s|[s.removed as i32,s.shapenum as i32,s.tilex as i32,s.tiley as i32,s.bonus.and_then(|b|BONUSES.iter().position(|v|*v==b)).map_or(-1,|i|i as i32)]).collect();
    for (kind,rows) in [doors,actors,statics].into_iter().enumerate(){
        for (i,chunk) in rows.chunks(BATCH).enumerate(){out.push(world_packet(l.mapnum as u32,kind as u8,i*BATCH,chunk));}
    }
    out
}
const TIMEOUT: Duration=Duration::from_secs(5);
#[derive(Clone,Copy,Debug)]
pub struct Pose { pub map:u32,pub x:i32,pub y:i32,pub angle:i32,pub alive:bool }
impl Pose {
    fn encode(self,id:u32)->[u8;25] {
        let mut b=[0;25]; b[..4].copy_from_slice(MAGIC);
        for (i,n) in [id,self.map,self.x as u32,self.y as u32,self.angle as u32].into_iter().enumerate(){b[4+i*4..8+i*4].copy_from_slice(&n.to_le_bytes());}
        b[24]=self.alive as u8;b
    }
    fn decode(b:&[u8])->Option<(u32,Self)> {
        if b.len()!=25 || &b[..4]!=MAGIC || b[24]>1{return None;}
        let n=|i:usize|u32::from_le_bytes(b[4+i*4..8+i*4].try_into().unwrap());
        let p=Self{map:n(1),x:n(2) as i32,y:n(3) as i32,angle:n(4) as i32,alive:b[24]==1};
        if !(0..360).contains(&p.angle) || p.x<0 || p.y<0 || p.x>0x40000000 || p.y>0x40000000{return None;}
        Some((n(0),p))
    }
}
const AMMO_MAGIC:&[u8;4]=b"RW04";
struct Peer { id:u32, pose:Pose, seen:Instant, ammo:i32, last_seq:Option<u32>, use_held:bool, last_shot:Instant }
fn valid_pose(l:&Level,p:Pose)->bool{
    if !p.alive || p.map as usize!=l.mapnum{return false;}
    let (x,y)=(p.x>>16,p.y>>16);
    if x<1||y<1||x>=l.width() as i32-1||y>=l.height() as i32-1{return false;}
    matches!(l.actorat[x as usize][y as usize],Blocker::None|Blocker::Actor(_))
}
fn remote_use(l:&mut Level,p:Pose){
    let (x,y)=(p.x>>16,p.y>>16);
    let (dx,dy)=match ((p.angle+45)%360)/90{0=>(1,0),1=>(0,-1),2=>(-1,0),_=>(0,1)};
    let (x,y)=((x+dx) as usize,(y+dy) as usize);
    if let Some(i)=l.doors.iter().position(|d|d.tilex==x&&d.tiley==y){
        let lock=l.doors[i].lock;
        if (1..=4).contains(&lock)&&l.stats.keys&(1<<(lock-1))==0{return;}
        // Remote use opens or holds doors; only the host can close manually.
        l.open_door(i);
    }
}
fn remote_ammo(l:&mut Level,p:Pose,ammo:&mut i32){
    if *ammo>=99{return;}
    for s in &mut l.statics{
        if s.removed || (s.tilex as i32)!=(p.x>>16) || (s.tiley as i32)!=(p.y>>16){continue;}
        let count=match s.bonus{Some(crate::game::Bonus::Clip)=>8,Some(crate::game::Bonus::Clip2)=>4,_=>continue};
        *ammo=(*ammo+crate::modcfg::scale(count,crate::modcfg::get().ammo_pickup_pct)).min(99);
        s.removed=true;
        break;
    }
}
fn input_packet(p:Pose,seq:u32,buttons:u8)->Vec<u8>{
    let mut b=p.encode(0).to_vec(); b.extend_from_slice(&seq.to_le_bytes());b.push(buttons&3);b
}
fn newer(seq:u32,old:Option<u32>)->bool{old.is_none_or(|n|seq!=n&&seq.wrapping_sub(n)<0x80000000)}

pub struct Session {
    socket:UdpSocket, host:Option<SocketAddr>, peers:HashMap<SocketAddr,Peer>,
    remote:HashMap<u32,(Pose,Instant)>, next_id:u32, last_send:Instant, seq:u32, pending_buttons:u8, ammo_seq:Option<u32>,
}
impl Session {
    pub fn from_env()->Result<Option<Self>,String>{
        let bind=std::env::var("WOLF_HOST").ok();
        let join=std::env::var("WOLF_JOIN").ok();
        if bind.is_some() && join.is_some(){return Err("Choose WOLF_HOST or WOLF_JOIN, not both".into());}
        if bind.is_none() && join.is_none(){return Ok(None);}
        let host=join.map(|s|s.parse::<SocketAddr>().map_err(|_|"WOLF_JOIN needs IP:port".to_string())).transpose()?;
        let addr=bind.unwrap_or_else(||if host.is_some_and(|a|a.is_ipv6()){"[::]:0".into()}else{"0.0.0.0:0".into()});
        let socket=UdpSocket::bind(addr).map_err(|e|e.to_string())?;
        socket.set_nonblocking(true).map_err(|e|e.to_string())?;
        eprintln!("LAN presence: {}",socket.local_addr().map_err(|e|e.to_string())?);
        Ok(Some(Self{socket,host,peers:HashMap::new(),remote:HashMap::new(),next_id:1,last_send:Instant::now()-Duration::from_secs(1),seq:0,pending_buttons:0,ammo_seq:None}))
    }
    pub fn is_client(&self)->bool{self.host.is_some()}
    pub fn tick(&mut self,pose:Pose,level:&mut Level,buttons:u8)->Vec<Pose>{
        self.pending_buttons|=buttons&3;
        let now=Instant::now();
        self.peers.retain(|_,p|now.duration_since(p.seen)<TIMEOUT);
        self.remote.retain(|_,(_,seen)|now.duration_since(*seen)<TIMEOUT);
        let mut buf=[0;1200];
        let mut world_received=false;
        for _ in 0..128 {
            match self.socket.recv_from(&mut buf){
                Ok((n,addr))=>{
                    if n>=4 && &buf[..4]==WORLD_MAGIC {
                        if self.host==Some(addr){apply_world(level,&buf[..n]);world_received=true;}
                        continue;
                    }
                    if n==12 && &buf[..4]==AMMO_MAGIC{
                        if self.host==Some(addr){
                            let seq=u32::from_le_bytes(buf[4..8].try_into().unwrap());
                            let ammo=i32::from_le_bytes(buf[8..12].try_into().unwrap());
                            if newer(seq,self.ammo_seq)&&(0..=99).contains(&ammo){level.stats.ammo=ammo;self.ammo_seq=Some(seq);}
                        }
                        continue;
                    }
                    let input=self.host.is_none()&&n==30;
                    let Some((id,p))=Pose::decode(&buf[..if input{25}else{n}]) else {continue};
                    if let Some(host)=self.host{
                        if addr==host && (self.remote.contains_key(&id)||self.remote.len()<LIMIT){self.remote.insert(id,(p,now));}
                    }else{
                        if !self.peers.contains_key(&addr)&&self.peers.len()<LIMIT-1{
                            let id=self.next_id;self.next_id=self.next_id.wrapping_add(1).max(1);
                            self.peers.insert(addr,Peer{id,pose:p,seen:now,ammo:crate::modcfg::get().start_ammo.clamp(0,99),last_seq:None,use_held:false,last_shot:now-Duration::from_secs(1)});
                        }
                        if let Some(peer)=self.peers.get_mut(&addr){
                            peer.seen=now;
                            if input{
                                let seq=u32::from_le_bytes(buf[25..29].try_into().unwrap());
                                if !newer(seq,peer.last_seq)||buf[29]>3{continue;}
                                peer.last_seq=Some(seq);peer.pose=p;
                                let use_down=buf[29]&1!=0;
                                if valid_pose(level,p)&&!level.dead{
                                    if use_down&&!peer.use_held{remote_use(level,p);}
                                    if buf[29]&2!=0&&peer.ammo>0&&now.duration_since(peer.last_shot)>=Duration::from_millis(350){
                                        peer.last_shot=now;peer.ammo-=1;level.network_pistol(p.x,p.y,p.angle);
                                    }
                                    remote_ammo(level,p,&mut peer.ammo);
                                }
                                peer.use_held=use_down;
                            }else{peer.pose=p;}
                        }
                    }
                }
                Err(e) if e.kind()==ErrorKind::WouldBlock=>break,
                Err(_)=>break,
            }
        }
        if world_received {
            // Rebuild client actor occupancy from the most recent received poses.
            for x in 0..level.width(){for y in 0..level.height(){
                if matches!(level.actorat[x][y],Blocker::Actor(_)){level.actorat[x][y]=Blocker::None;}
            }}
            for (i,a) in level.actors.iter().enumerate(){
                if a.removed || a.flags & crate::actors::FL_SHOOTABLE==0{continue;}
                let (x,y)=(a.x>>16,a.y>>16);
                if x>=0&&y>=0&&x<level.width() as i32&&y<level.height() as i32&&level.actorat[x as usize][y as usize]==Blocker::None{
                    level.actorat[x as usize][y as usize]=Blocker::Actor(i);
                }
            }
        }
        if now.duration_since(self.last_send)>=Duration::from_millis(50){
            self.last_send=now;
            if let Some(host)=self.host{self.seq=self.seq.wrapping_add(1);let _=self.socket.send_to(&input_packet(pose,self.seq,self.pending_buttons),host);self.pending_buttons=0;}
            else{
                let packets=world_packets(level);
                for (&addr,peer) in &self.peers{
                    if peer.pose.map==pose.map{for packet in &packets{let _=self.socket.send_to(packet,addr);}}
                    if let Some(seq)=peer.last_seq{
                        let mut b=AMMO_MAGIC.to_vec();b.extend_from_slice(&seq.to_le_bytes());b.extend_from_slice(&peer.ammo.to_le_bytes());let _=self.socket.send_to(&b,addr);
                    }
                    let _=self.socket.send_to(&pose.encode(0),addr);
                    for other in self.peers.values().filter(|p|p.id!=peer.id){let _=self.socket.send_to(&other.pose.encode(other.id),addr);}
                }
            }
        }
        let poses:Vec<Pose>=if self.host.is_some(){self.remote.values().map(|(p,_)|*p).collect()}else{self.peers.values().map(|p|p.pose).collect()};
        poses.into_iter().filter(|p|p.map==pose.map&&p.alive).collect()
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn packet_roundtrip(){let p=Pose{map:3,x:65536,y:123,angle:359,alive:true};let (id,q)=Pose::decode(&p.encode(4)).unwrap();assert_eq!((id,q.map,q.x,q.y,q.angle,q.alive),(4,3,65536,123,359,true));}
    #[test] fn input_sequence_wrap(){assert!(newer(0,Some(u32::MAX)));assert!(!newer(7,Some(7)));assert!(!newer(6,Some(7)));let p=Pose{map:0,x:1,y:1,angle:0,alive:true};let b=input_packet(p,42,255);assert_eq!(b.len(),30);assert_eq!(b[29],3);assert!(Pose::decode(&b[..25]).is_some());}
    #[test] fn rejects_invalid(){assert!(Pose::decode(&[0;25]).is_none());let p=Pose{map:0,x:0,y:0,angle:360,alive:true};assert!(Pose::decode(&p.encode(0)).is_none());}
}
