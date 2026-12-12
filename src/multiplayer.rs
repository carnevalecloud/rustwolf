//! Experimental LAN presence transport. Not a shared-world simulation.
use std::{collections::HashMap, io::ErrorKind, net::{SocketAddr,UdpSocket}, time::{Duration,Instant}};
const MAGIC: &[u8;4]=b"RW01";
const LIMIT: usize=8;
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
    pub fn tick(&mut self,pose:Pose)->Vec<Pose>{
        let now=Instant::now();
        self.peers.retain(|_,p|now.duration_since(p.seen)<TIMEOUT);
        self.remote.retain(|_,(_,seen)|now.duration_since(*seen)<TIMEOUT);
        let mut buf=[0;128];
        for _ in 0..128 {
            match self.socket.recv_from(&mut buf){
                Ok((n,addr))=>{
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
                for (&addr,peer) in &self.peers{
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
