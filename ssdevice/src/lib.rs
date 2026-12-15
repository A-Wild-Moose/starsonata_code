use futures::StreamExt;
use pcap::{Active, Capture, Device, Packet, PacketCodec, PacketStream};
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

fn new_stream(device: Device) -> PacketStream<Active, SSPacketCodec> {
    let mut cap = Capture::from_device(device).expect("Unable to create capture from device")
        .immediate_mode(true)
        .open().expect("Unable to activate device")
        .setnonblock().expect("Unable to set non blocking");
    
    let _ = cap.filter("src host 51.222.248.34", true);  // ss live "liberty" server
    
    cap.stream(SSPacketCodec{}).expect("Unable to open stream on device")
}

pub async fn async_get_ss_pcap_stream() -> Result<PacketStream<Active, SSPacketCodec>, SSDeviceError> {
    let devices = Device::list().expect("Device lookup failed");

    for device in devices {
        println!("Testing device {:?}", device.desc);

        let mut stream = new_stream(device.clone());
        match timeout(Duration::new(1, 0), stream.next()).await {
            Ok(_) => return Ok(stream),
            Err(_) => eprintln!("\tNo data recieved on this device..."),
        }
    }

    return Err(SSDeviceError::NoCaptureDeviceError())
}
