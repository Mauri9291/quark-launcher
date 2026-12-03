//! Servidores de verdad: busca en Modrinth y hace ping a los primeros y a algunos conocidos.
//! No toca nada. cargo run --example servers
use quark_lib::mc::modrinth::{self, Cache};
use quark_lib::mc::servers::{self, ListingFilters};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = modrinth::client();
    let cache = tokio::sync::Mutex::new(Cache::default());
    let page = servers::search(&client, &cache, "", 0, &ListingFilters::default()).await?;
    println!("servidores en Modrinth: {} (esta página: {})", page.total, page.hits.len());
    for h in page.hits.iter().take(4) {
        println!("  {} · {} · {:?} · {:?}/{:?} · {:?}", h.title, h.address, h.content, h.players_online, h.players_max, h.version);
    }
    let vanilla = servers::search(&client, &cache, "", 0, &ListingFilters { categories: vec!["vanilla-like".into()], version: None }).await?;
    println!("vanilla-like: {}", vanilla.total);

    let mut addrs: Vec<String> = page.hits.iter().take(4).map(|h| h.address.clone()).collect();
    addrs.extend(["mc.hypixel.net", "play.cubecraft.net", "no-existe.quark-prueba.invalid", "127.0.0.1:1"].map(String::from));
    for a in addrs {
        let t = std::time::Instant::now();
        match servers::ping(&a).await {
            Ok(s) => {
                let motd: String = s.motd.iter().map(|x| x.text.as_str()).collect();
                println!(
                    "PING {a}: {} ms · {}/{} · {} (p{}) · ícono {} · colores {} · «{}»",
                    s.latency_ms,
                    s.players_online,
                    s.players_max,
                    s.version,
                    s.protocol,
                    s.icon.as_ref().map(|i| i.len()).unwrap_or(0),
                    s.motd.iter().filter(|x| x.color.is_some()).count(),
                    motd.replace('\n', " / ")
                );
            }
            Err(e) => println!("PING {a}: error «{e:#}» en {} ms", t.elapsed().as_millis()),
        }
    }
    Ok(())
}
