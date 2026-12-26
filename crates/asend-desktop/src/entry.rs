use crate::prelude::*;
use crate::*;

pub(crate) fn run(data_dir: &Path) -> i32 {
    let db = data_dir.join(MESSAGES_DB_FILE);
    if !db.exists() {
        eprintln!("asend-desktop failed: db not found");
        return 1;
    }
    let _data_dir_guard = match DataDir::open_read_only(data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-desktop failed: {error}");
            return 1;
        }
    };
    let app = match open_app(&_data_dir_guard) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-desktop failed: {error}");
            return 1;
        }
    };
    let snapshot = match app.snapshot() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("asend-desktop failed: {error}");
            return 1;
        }
    };
    println!(
        "asend-desktop snapshot messages={} deliveries={} receipt_evidence={}",
        snapshot.counts.messages, snapshot.counts.deliveries, snapshot.counts.receipt_evidence
    );
    for delivery in snapshot.deliveries {
        println!(
            "delivery message={} state={:?} result={} endpoint={} target_domain={} target_peer={}",
            hex(&delivery.message_id),
            delivery.state,
            delivery
                .receipt_result
                .map(|value| value.to_string())
                .unwrap_or_else(|| "none".to_string()),
            hex(&delivery.endpoint_id),
            hex(&delivery.target.domain_id),
            hex(&delivery.target.peer_id)
        );
    }
    0
}

pub(crate) async fn run_cli() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("capabilities") {
        println!(
            "{}",
            asend_kernel::config::BuildProfile::Desktop.summary_line()
        );
        return;
    }
    if args.first().map(String::as_str) == Some("serve") {
        let mut data_dir: Option<PathBuf> = None;
        let mut bind: SocketAddr = "127.0.0.1:0".parse().expect("default bind");
        let mut platform_overrides = HostingPlatformOverrides::new();
        let mut index = 1;
        while index < args.len() {
            let flag = args[index].as_str();
            let Some(value) = args.get(index + 1) else {
                eprintln!(
                    "usage: asend-desktop serve --data-dir DIR [--bind ADDR] [--platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL]"
                );
                std::process::exit(2);
            };
            let parsed = match flag {
                "--data-dir" if !value.is_empty() => {
                    data_dir = Some(PathBuf::from(value));
                    Ok(())
                }
                "--bind" => value
                    .parse::<SocketAddr>()
                    .map(|addr| bind = addr)
                    .map_err(|_| "invalid --bind".to_string()),
                _ if HostingPlatformKey::from_cli_flag(flag).is_some() => platform_overrides
                    .apply_cli_flag(flag, value)
                    .map_err(|e| e.to_string()),
                _ => Err(format!("invalid serve flag: {flag}")),
            };
            if let Err(error) = parsed {
                eprintln!("{error}");
                eprintln!(
                    "usage: asend-desktop serve --data-dir DIR [--bind ADDR] [--platform-enable true --platform-tenant HEX --platform-service-domain HEX --platform-service-peer HEX --platform-data-location LABEL]"
                );
                std::process::exit(2);
            }
            index += 2;
        }
        let Some(data_dir) = data_dir else {
            eprintln!("usage: asend-desktop serve --data-dir DIR [--bind ADDR]");
            std::process::exit(2);
        };
        let platform = match platform_overrides.resolve() {
            Ok(config) => config,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        };
        let code = serve(&data_dir, bind, platform).await;
        std::process::exit(code);
    }
    let data_dir = match args.as_slice() {
        [flag, value] if flag == "--data-dir" && !value.is_empty() => PathBuf::from(value),
        _ => {
            eprintln!("usage: asend-desktop --data-dir DIR");
            std::process::exit(2);
        }
    };
    std::process::exit(run(&data_dir));
}
