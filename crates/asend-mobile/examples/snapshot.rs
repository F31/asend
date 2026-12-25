use std::path::PathBuf;

use asend_mobile::{capability_summary, MobileInstance};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("capabilities") => println!("{}", capability_summary()),
        Some("snapshot") => {
            let dir = match args.as_slice() {
                [_, flag, value] if flag == "--data-dir" && !value.is_empty() => {
                    PathBuf::from(value)
                }
                _ => {
                    eprintln!("usage: asend-mobile-example snapshot --data-dir DIR");
                    std::process::exit(2);
                }
            };
            let mut instance = match MobileInstance::open(&dir) {
                Ok(instance) => instance,
                Err(error) => {
                    eprintln!("mobile open failed: {error}");
                    std::process::exit(1);
                }
            };
            match instance.snapshot() {
                Ok(snapshot) => println!(
                    "mobile snapshot messages={} deliveries={} receipt_evidence={}",
                    snapshot.counts.messages,
                    snapshot.counts.deliveries,
                    snapshot.counts.receipt_evidence
                ),
                Err(error) => {
                    eprintln!("mobile snapshot failed: {error}");
                    instance.close();
                    std::process::exit(1);
                }
            }
            instance.close();
        }
        _ => {
            eprintln!("usage: asend-mobile-example capabilities | snapshot --data-dir DIR");
            std::process::exit(2);
        }
    }
}
