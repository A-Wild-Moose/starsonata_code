use futures::StreamExt;
use pcap::{Active, Capture, Device, Packet, PacketCodec, PacketStream};
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;
use std::time::Duration;
use thiserror::Error;


#[derive(Error, Debug)]
pub enum SSDeviceError {
    #[error("Unable to find a capture device")]
    NoCaptureDeviceError(),
}


pub struct SSPacketCodec;

impl PacketCodec for SSPacketCodec {
    type Item = Box<[u8]>;

    fn decode(&mut self, packet: Packet) -> Self::Item {
        // println!("caplen: {}, len: {}", packet.header.caplen, packet.header.len);
        packet.data.into()
    }
}

async fn new_stream(device: Device) -> PacketStream<Active, SSPacketCodec> {
    let mut cap = Capture::from_device(device).expect("Unable to create capture from device")
        .immediate_mode(true)
        .open().expect("Unable to activate device")
        .setnonblock().expect("Unable to set non blocking");
    
    let _ = cap.filter("src host 51.222.248.34", true);  // ss live "liberty" server
    
    cap.stream(SSPacketCodec{}).expect("Unable to open stream on device")
}

pub fn get_ss_pcap_stream(rt: Option<Runtime>) -> Result<PacketStream<Active, SSPacketCodec>, SSDeviceError> {
    let rt = match rt {
        Some(a) => a,
        None => {
            Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()
                .expect("Unable to build current thread runtime")
        }
    };
    
    for device in Device::list().expect("Device lookup failed") {
        println!("\tTesting device {:?}", device.desc);

        let mut stream = rt.block_on(new_stream(device));
        match rt.block_on(async {timeout(Duration::new(1, 0), stream.next()).await}) {
            Ok(_) => return Ok(stream),
            Err(_) => {}
        }
    }

    return Err(SSDeviceError::NoCaptureDeviceError())
}

pub async fn async_get_ss_pcap_stream() -> Result<PacketStream<Active, SSPacketCodec>, SSDeviceError> {
    for device in Device::list().expect("Device lookup failed") {
        println!("\tTesting device {:?}", device.desc);

        let mut stream = new_stream(device).await;
        match timeout(Duration::new(1, 0), stream.next()).await {
            Ok(a) => println!("{:?}", String::from_utf8_lossy(&a.unwrap().unwrap())), //return Ok(stream),
            Err(_) => {}
        }
    }

    return Err(SSDeviceError::NoCaptureDeviceError())
}
