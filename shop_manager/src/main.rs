use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::Duration;

use futures::StreamExt;
use regex::Regex;
use once_cell::sync::Lazy;
use colored::Colorize;
use thousands::Separable;
use tokio::runtime::Builder;
use tokio::signal::ctrl_c;
use tokio::time::timeout;

use ssdevice::async_get_ss_pcap_stream;


async fn convert_price(a: &str) -> i64 {
    let b = a.replace(",", "");  // american style, know that these are thousands separators

    if b.ends_with(&['t', 'b','m'][..]) {
        let (v, suf) = b.split_at_checked(b.len() - 1).unwrap();
        let mut val = v.parse::<f64>().unwrap();
        match suf {
            "t" => val = val * f64::powi(10.0, 12),
            "b" => val = val * f64::powi(10.0, 9),
            "m" => val = val * f64::powi(10.0, 6),
            _ => panic!("unexpected suffix")
        }
        val as i64
    } else {
        a.parse::<i64>().unwrap()
    }
}

async fn check_update_price(prices: Vec<i64>, shops: Vec<String>) -> (Option<i64>, Option<i64>, Option<i64>){
    let original_price = match shops.iter().position(|r| r == "Shadow Shop") {
        Some(a) => Some(prices[a]),
        None => None
    };

    let (cheapest_price, new_price) = if prices.len() > 0 {
        let np = match shops[0].as_str() {
            "Shadow Shop" => prices[0],
            // "SPEXual Healing (stocking)" => prices[0],
            "need something?" => prices[0],
            "YP Shop" => prices[0],
            "Slade's Shop" => prices[0],
            "zel fine dining" => prices[0],
            "MBGA Shop" => prices[0],
            "Pun and Done" => prices[0],
            "Firestar Base" => prices[0],
            "BASED" => prices[0],
            "Maly Shop" => prices[0],
            "pp" => prices[0],
            "Pete's Place" => prices[0],
            _ => (0.99 * prices[0] as f64) as i64
        };
        (Some(prices[0]), Some(np))
    } else {
        (None, None)
    };
    (original_price, cheapest_price, new_price)
}

async fn print_price_update(item: &str, original: Option<i64>, cheapest: Option<i64>, new: Option<i64>) -> Option<String> {
    let width = 40;
    // case 1: original == cheapest == new
    // case 2: original > cheapest > new
    // case 3: None, cheapest > new
    // case 4: none available
    // sellprice | buyprice | maxbuy | maxsell | maxmake | name
    let (msg, line) = match (original, cheapest, new) {
        (Some(o), Some(c), Some(n)) => {
            match o > c {
                true => (
                    format!(
                        "{:width$} :: original: {:15} cheapest: {:15} now selling: {:15}",
                        item,
                        o.separate_with_commas().red(),
                        c.separate_with_commas().yellow(),
                        n.separate_with_commas().green()
                    ),
                    Some(format!("{n} | 1 | 100 | 0 | 0 | {item}").to_string())
                ),
                false => (
                    format!(
                        "{:width$} :: original: {:15} cheapest: {:15} now selling: {:15}",
                        item,
                        o.separate_with_commas().green(),
                        c.separate_with_commas().green(),
                        n.separate_with_commas().green()
                    ),
                    Some(format!("{n} | 1 | 100 | 0 | 0 | {item}").to_string())
                )
            }
        },
        (None, Some(c), Some(n)) => (
            format!(
                "{:width$} :: original: {:15} cheapest: {:15} now selling: {:15}",
                item,
                "-".red(),
                c.separate_with_commas().yellow(),
                n.separate_with_commas().green()
            ),
            Some(format!("{n} | 1 | 100 | 0 | 0 | {item}").to_string())
        ),
        (None, None, None) => (
            format!("{:width$} :: {}", item, "no available sale points, manual entry required".red()),
            None
        ),
        _ => panic!("unknown combination of original, cheapest, and new prices.")
    };
    println!("{}", msg);
    line
}


#[tokio::main(flavor = "current_thread")]
async fn main() {
    let running = Arc::new(Mutex::new(true));
    let r_clone = running.clone();

    let mut stream = async_get_ss_pcap_stream().await.unwrap();

    static RE_MC: Lazy<Regex> = Lazy::new(|| Regex::new(
        r"\x10\x09\[\[(?<item>[[:word:] '-]*)\]\][\r\n]{2}   Average(?ms:.*?)Most profitable"
    ).unwrap());

    // [ 0]   2.00b (  14): @["Free Market" :148242573 (Cheaps)]
    static RE_SHOPS: Lazy<Regex> = Lazy::new(|| Regex::new(
        r#"  \[..\][ ]*(?<price>[\d\.]*[tbm]?) \(.{4}\): @\[".*" :\d* \((?<shop>[[:word:] ]*)\)\][\r\n]"#
    ).unwrap());

    let mut lines: Vec<String> = Vec::with_capacity(50);

    // let file = File::create("raw/raw.txt").unwrap();
    // let mut wrt = BufWriter::new(&file);

    tokio::spawn(async move {
        match ctrl_c().await {
            Ok(()) => {
                *r_clone.lock().expect("Unable to acquire running lock") = false;
                println!("recieved ctrl_c");
            },
            Err(err) => {
                eprintln!("Unable to listen for shutdown signal: {}", err);
                *r_clone.lock().expect("Unable to acquire running lock") = false;
            }
        }
    });

    while *running.lock().expect("Unable to acquire running lock") {
        let raw_data = match timeout(Duration::new(1, 0), stream.next()).await {
            Ok(a) => a.unwrap().unwrap(),
            Err(_) => continue
        };
        let data = String::from_utf8_lossy(&raw_data);
        println!("\n[]{}", data);

        for cmatch in RE_MC.find_iter(&data) {
            let mc_data = cmatch.as_str();

            let cap = RE_MC.captures(cmatch.as_str()).unwrap();
            let item = cap.name("item").unwrap().as_str();

            let mut prices: Vec<i64> = Vec::with_capacity(5);
            let mut shops: Vec<String> = Vec::with_capacity(5);

            for shop_caps in RE_SHOPS.captures_iter(mc_data) {
                let (_, [price, shop]) = shop_caps.extract();
                prices.push(convert_price(price).await);
                shops.push(shop.to_string());
            }

            let (original, cheap, new_price) = check_update_price(prices, shops).await;

            let line = print_price_update(item, original, cheap, new_price).await;
            match line {
                Some(l) => lines.push(l),
                None => {}
            }
        }
    }

    println!("\n\n{}", "sellprice | buyprice | maxbuy | maxsell | maxmake | name");
    for line in lines.iter() {
        println!("{}", line);
    }
}


// fn main2() {
//     let file = File::open("raw/raw.txt").unwrap();
//     let mut rdr = BufReader::new(file);

//     let mut buf: Vec<u8> = vec![];

//     let _ = rdr.read_to_end(&mut buf).unwrap();
//     let data = String::from_utf8_lossy(&buf);

//     static RE_MC: Lazy<Regex> = Lazy::new(|| Regex::new(
//         r"\x10\x09(?<item>[[:word:] '-]*)[\r\n]{2}   Average(?ms:.*?)Most profitable"
//     ).unwrap());

//     // [ 0]  12.17b (   1): Free Market: Cult of Labrador
//     static RE_shops: Lazy<Regex> = Lazy::new(|| Regex::new(
//         r"  \[..\][ ]*(?<price>[\d\.]*[tbm]?) \(.*\): .*: (?<shop>.*)[\r\n]"
//     ).unwrap());

//     let mut lines: Vec<String> = Vec::with_capacity(50);

//     for cmatch in RE_MC.find_iter(&data) {
//         let mc_data = cmatch.as_str();

//         let cap = RE_MC.captures(cmatch.as_str()).unwrap();
//         let item = cap.name("item").unwrap().as_str();

//         let mut prices: Vec<i64> = Vec::with_capacity(5);
//         let mut shops: Vec<String> = Vec::with_capacity(5);
        
//         for shop_caps in RE_shops.captures_iter(mc_data) {
//             let (_, [price, shop]) = shop_caps.extract();
//             prices.push(convert_price(price));
//             shops.push(shop.to_string());
//         }

//         let (original, cheap, new_price) = check_update_price(prices, shops);

//         let line = print_price_update(item, original, cheap, new_price);
//         match line {
//             Some(l) => lines.push(l),
//             None => {}
//         }
//     }

//     println!("\n\n{}", "sellprice | buyprice | maxbuy | maxsell | maxmake | name");
//     for line in lines.iter() {
//         println!("{}", line);
//     }
// }

// fn main1() {

//     let running = Arc::new(AtomicBool::new(true));
//     let r = running.clone();

//     ctrlc::set_handler(move || {
//         r.store(false, Ordering::SeqCst);
//     }).expect("Error setting Ctrl-C handler");

    
//     let mut main_device = Device::lookup().unwrap().unwrap();
//     let devices = Device::list().unwrap();

//     // println!("{}", main_device.name);

//     for dev in devices.iter(){
//         // println!("{}, {}", dev.name, dev.desc.clone().unwrap());
//         if dev.desc.clone().unwrap().contains("Mullvad Tunnel") {
//             main_device = dev.clone();
//         }
//     }

//     // capture device
//     let mut cap = Capture::from_device(main_device).unwrap().open().unwrap();
    
//     // set the filters on the packat reading
//     let _ = cap.filter(
//         "src host 51.222.248.34", true
//     );

//     let file = File::create("raw/raw.txt").unwrap();
//     let mut wrt = BufWriter::new(&file);

//     while running.load(Ordering::SeqCst) {
//         let packet = cap.next_packet().unwrap();
//         let data = String::from_utf8_lossy(packet.data);
        
//         wrt.write(&packet.data).unwrap();
//     }
// }
