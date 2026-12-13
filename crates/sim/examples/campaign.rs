//! Prints the campaign region a seed generates, as the base screen shows it.
//!
//! cargo run -p sim --example campaign -- <seed> [--json]

use sim::{Campaign, Terrain};

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(42);
    let json = args.any(|a| a == "--json");
    let campaign = Campaign::new(seed);
    let view = campaign.view();
    if json {
        println!("{}", serde_json::to_string(&view).expect("view serialises"));
        return;
    }
    println!("{} (seed {seed})", view.region);
    for y in 0..view.height {
        let row: String = (0..view.width)
            .map(|x| {
                if view.base.x == x && view.base.y == y {
                    return 'B';
                }
                if let Some(o) = view
                    .outposts
                    .iter()
                    .find(|o| o.cell.x == x && o.cell.y == y)
                {
                    return char::from_digit(o.id, 10).unwrap_or('?');
                }
                match view.terrain[(y * view.width + x) as usize] {
                    Terrain::Sea => '~',
                    Terrain::Coast => ',',
                    Terrain::Plains => '.',
                    Terrain::Forest => '^',
                    Terrain::Hills => 'n',
                    Terrain::Mountains => 'A',
                }
            })
            .collect();
        println!("  {row}");
    }
    for o in &view.outposts {
        println!(
            "  {} {:<10} {:?} {:?}, threat {}-{}, reward {}, {:?}",
            o.id, o.name, o.kind, o.objective, o.threat_low, o.threat_high, o.reward, o.status
        );
    }
}
