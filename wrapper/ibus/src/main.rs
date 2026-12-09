mod core_client;
mod engine;
mod ibus_text;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use zbus::connection::Builder;
use zbus::zvariant::OwnedObjectPath;
use zbus::{interface, ObjectServer};

use core_client::CoreClient;
use engine::{Engine, EngineService};

const BUS_NAME: &str = "org.freedesktop.IBus.RumiIME";
const FACTORY_PATH: &str = "/org/freedesktop/IBus/Factory";

struct Factory {
	core: Arc<Mutex<CoreClient>>,
	counter: Mutex<u64>,
}

#[interface(name = "org.freedesktop.IBus.Factory")]
impl Factory {
	async fn create_engine(
		&self,
		engine_name: &str,
		#[zbus(object_server)] server: &ObjectServer,
	) -> zbus::fdo::Result<OwnedObjectPath> {
		let n = {
			let mut guard = self.counter.lock().unwrap();
			*guard += 1;
			*guard
		};
		let path_string = format!("/org/freedesktop/IBus/Engine/{}", n);
		let path = OwnedObjectPath::try_from(path_string.as_str())
			.map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
		let session = format!("{}-{}", engine_name, n);
		let engine = Engine::new(session.clone(), self.core.clone());
		server
			.at(&path, engine)
			.await
			.map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
		let service = EngineService::new(session, path.clone(), self.core.clone());
		server
			.at(&path, service)
			.await
			.map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
		Ok(path)
	}
}

struct FactoryService;

#[interface(name = "org.freedesktop.IBus.Service")]
impl FactoryService {
	async fn destroy(&self) {
		std::process::exit(0);
	}
}

//ibus-daemonのバスアドレスを探す。
//優先順位: 環境変数IBUS_ADDRESS、~/.config/ibus/bus/配下の最新ファイル。
fn find_ibus_address() -> Option<String> {
	if let Ok(addr) = std::env::var("IBUS_ADDRESS") {
		if addr.is_empty() == false {
			return Some(clean_address(&addr));
		}
	}
	let config_home = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| {
		let home = std::env::var("HOME").unwrap_or_default();
		format!("{}/.config", home)
	});
	let bus_dir = PathBuf::from(config_home).join("ibus").join("bus");
	let mut candidate_list: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
	if let Ok(entry_list) = std::fs::read_dir(&bus_dir) {
		for entry in entry_list.flatten() {
			if let Ok(meta) = entry.metadata() {
				if meta.is_file() {
					let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
					candidate_list.push((mtime, entry.path()));
				}
			}
		}
	}
	candidate_list.sort_by(|a, b| b.0.cmp(&a.0));
	for (_, path) in candidate_list {
		if let Ok(content) = std::fs::read_to_string(&path) {
			for line in content.lines() {
				if let Some(value) = line.strip_prefix("IBUS_ADDRESS=") {
					return Some(clean_address(value.trim()));
				}
			}
		}
	}
	None
}

//zbusのアドレスパーサが困るguid=...を取り除く
fn clean_address(addr: &str) -> String {
	let part_list: Vec<&str> = addr.split(',').filter(|p| p.starts_with("guid=") == false).collect();
	part_list.join(",")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
	let address = match find_ibus_address() {
		Some(a) => a,
		None => {
			eprintln!("rumi-ime-ibus: ibus-daemon address not found (IBUS_ADDRESS unset, no bus file)");
			std::process::exit(1);
		}
	};
	let factory = Factory {
		core: Arc::new(Mutex::new(CoreClient::new())),
		counter: Mutex::new(0),
	};
	let _connection = Builder::address(address.as_str())?
		.name(BUS_NAME)?
		.serve_at(FACTORY_PATH, factory)?
		.serve_at(FACTORY_PATH, FactoryService)?
		.build()
		.await?;
	eprintln!("rumi-ime-ibus: serving {} at {}", BUS_NAME, FACTORY_PATH);
	std::future::pending::<()>().await;
	Ok(())
}
