//! Experimental LAN presence transport. Not a shared-world simulation.
use std::{collections::HashMap, io::ErrorKind, net::{SocketAddr,UdpSocket}, time::{Duration,Instant}};
const MAGIC: &[u8;4]=b"RW01";
const LIMIT: usize=8;
const WORLD_MAGIC: &[u8;4]=b"RW02";
const BATCH: usize=48;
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
                a.state=n(0);a.x=n(1);a.y=n(2);a.dir=n(3) as u8;a.removed=n(4)!=0;
                a.tilex=a.x>>16;a.tiley=a.y>>16;
            }
            2=>{if let Some(s)=l.statics.get_mut(idx){s.removed=n(0)!=0;}}
            _=>return,
        }
    }
}
fn world_packets(l:&Level)->Vec<Vec<u8>>{
    let mut out=Vec::new();
    let doors:Vec<_>=l.doors.iter().map(|d|[match d.action{DoorAction::Open=>0,DoorAction::Closed=>1,DoorAction::Opening=>2,DoorAction::Closing=>3},d.position,d.ticcount,0,0]).collect();
    let actors:Vec<_>=l.actors.iter().map(|a|[a.state,a.x,a.y,a.dir as i32,a.removed as i32]).collect();
    let statics:Vec<_>=l.statics.iter().map(|s|[s.removed as i32,0,0,0,0]).collect();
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
struct Peer { id:u32, pose:Pose, seen:Instant }
pub struct Session {
    socket:UdpSocket, host:Option<SocketAddr>, peers:HashMap<SocketAddr,Peer>,
    remote:HashMap<u32,(Pose,Instant)>, next_id:u32, last_send:Instant,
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
        Ok(Some(Self{socket,host,peers:HashMap::new(),remote:HashMap::new(),next_id:1,last_send:Instant::now()-Duration::from_secs(1)}))
    }
    pub fn is_client(&self)->bool{self.host.is_some()}
    pub fn tick(&mut self,pose:Pose,level:&mut Level)->Vec<Pose>{
        let now=Instant::now();
        self.peers.retain(|_,p|now.duration_since(p.seen)<TIMEOUT);
        self.remote.retain(|_,(_,seen)|now.duration_since(*seen)<TIMEOUT);
        let mut buf=[0;1200];
        for _ in 0..128 {
            match self.socket.recv_from(&mut buf){
                Ok((n,addr))=>{
                    if n>=4 && &buf[..4]==WORLD_MAGIC {
                        if self.host==Some(addr){apply_world(level,&buf[..n]);}
                        continue;
                    }
                    let Some((id,p))=Pose::decode(&buf[..n]) else {continue};
                    if let Some(host)=self.host{
                        if addr==host && (self.remote.contains_key(&id)||self.remote.len()<LIMIT){self.remote.insert(id,(p,now));}
                    }else if let Some(peer)=self.peers.get_mut(&addr){peer.pose=p;peer.seen=now;}
                    else if self.peers.len()<LIMIT-1{
                        let id=self.next_id;self.next_id=self.next_id.wrapping_add(1).max(1);
                        self.peers.insert(addr,Peer{id,pose:p,seen:now});
                    }
                }
                Err(e) if e.kind()==ErrorKind::WouldBlock=>break,
                Err(_)=>break,
            }
        }
        if now.duration_since(self.last_send)>=Duration::from_millis(50){
            self.last_send=now;
            if let Some(host)=self.host{let _=self.socket.send_to(&pose.encode(0),host);}
            else{
                let packets=world_packets(level);
                for (&addr,peer) in &self.peers{
                    if peer.pose.map==pose.map{for packet in &packets{let _=self.socket.send_to(packet,addr);}}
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
    #[test] fn rejects_invalid(){assert!(Pose::decode(&[0;25]).is_none());let p=Pose{map:0,x:0,y:0,angle:360,alive:true};assert!(Pose::decode(&p.encode(0)).is_none());}
}
