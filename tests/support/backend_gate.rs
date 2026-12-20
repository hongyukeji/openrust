//! 让真实客户端经历连接中断和后端切换，代理只监听回环地址。
use std::{net::SocketAddr, sync::mpsc, thread, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc::{UnboundedSender, unbounded_channel},
    task::JoinSet,
};

type Change = (Option<SocketAddr>, mpsc::Sender<()>);
pub(super) struct Endpoint {
    pub address: SocketAddr,
    control: Option<UnboundedSender<Change>>,
    task: Option<thread::JoinHandle<()>>,
}
impl Endpoint {
    pub fn new(initial: SocketAddr) -> Self {
        let (tx, mut rx) = unbounded_channel::<Change>();
        let (ready, address) = mpsc::channel();
        let task = thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move{
 let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
 ready.send(listener.local_addr().unwrap()).unwrap();
 let mut clients=JoinSet::new();
 let mut target=Some(initial);
 loop{tokio::select!{
 change=rx.recv()=>{
 clients.shutdown().await;
 let Some((next,done))=change else{break};
 target=next;
 let _=done.send(());
 },
 _=clients.join_next(),if !clients.is_empty()=>{},
 accepted=listener.accept()=>{
 let (mut client,_)=accepted.unwrap();
 if let Some(addr)=target{
 clients.spawn(async move{
 if let Ok(Ok(mut server))=tokio::time::timeout(Duration::from_secs(1),TcpStream::connect(addr)).await{
 let _=tokio::io::copy_bidirectional(&mut client,&mut server).await;
 }
 });
 }
 }
 }}
 });
        });
        Self {
            address: address.recv_timeout(Duration::from_secs(5)).unwrap(),
            control: Some(tx),
            task: Some(task),
        }
    }
    pub fn change(&self, target: Option<SocketAddr>) {
        let (tx, rx) = mpsc::channel();
        self.control.as_ref().unwrap().send((target, tx)).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        self.control.take();
        let result = self.task.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}
