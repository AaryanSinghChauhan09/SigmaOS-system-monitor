use sigmaos_system_monitor::{Event, Monitor, SystemMonitor};
use std::process;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: {} <command> [args]", args[0]);
        eprintln!("Commands:");
        eprintln!("  add-monitor <id> <name> <kind> <detail> - Add a monitor");
        eprintln!("  list-monitors - List all monitors");
        eprintln!("  get-monitor <id> - Get monitor by ID");
        eprintln!("  add-event <id> <subject> <detail> <timestamp> - Add an event");
        eprintln!("  list-events - List all events");
        eprintln!("  get-event <id> - Get event by ID");
        eprintln!("  status - Show system monitor status");
        process::exit(1);
    }

    let mut monitor = SystemMonitor::new("SystemMonitor");

    let result = match args[1].as_str() {
        "add-monitor" => {
            if args.len() < 6 {
                eprintln!("Usage: {} add-monitor <id> <name> <kind> <detail>", args[0]);
                process::exit(1);
            }
            let monitor_item = Monitor {
                id: args[2].clone(),
                name: args[3].clone(),
                kind: args[4].clone(),
                detail: args[5].clone(),
            };
            monitor.add_monitor(monitor_item)?;
            println!("Monitor added successfully");
            Ok(())
        }
        "list-monitors" => {
            let monitors = monitor.list_monitors();
            println!("Monitors: {}", monitors.len());
            for m in monitors {
                println!("  {}: {} ({}) - {}", m.id, m.name, m.kind, m.detail);
            }
            Ok(())
        }
        "get-monitor" => {
            if args.len() < 3 {
                eprintln!("Usage: {} get-monitor <id>", args[0]);
                process::exit(1);
            }
            match monitor.get_monitor(&args[2]) {
                Some(m) => {
                    println!("Monitor: {}", m.name);
                    println!("  ID: {}", m.id);
                    println!("  Kind: {}", m.kind);
                    println!("  Detail: {}", m.detail);
                    Ok(())
                }
                None => {
                    eprintln!("Monitor not found");
                    process::exit(1);
                }
            }
        }
        "add-event" => {
            if args.len() < 6 {
                eprintln!(
                    "Usage: {} add-event <id> <subject> <detail> <timestamp>",
                    args[0]
                );
                process::exit(1);
            }
            let timestamp: u64 = args[5].parse().unwrap_or(0);
            let event = Event {
                id: args[2].clone(),
                subject: args[3].clone(),
                detail: args[4].clone(),
                timestamp,
            };
            monitor.add_event(event)?;
            println!("Event added successfully");
            Ok(())
        }
        "list-events" => {
            let events = monitor.list_events();
            println!("Events: {}", events.len());
            for e in events {
                println!(
                    "  {}: {} - {} (ts: {})",
                    e.id, e.subject, e.detail, e.timestamp
                );
            }
            Ok(())
        }
        "get-event" => {
            if args.len() < 3 {
                eprintln!("Usage: {} get-event <id>", args[0]);
                process::exit(1);
            }
            match monitor.get_event(&args[2]) {
                Some(e) => {
                    println!("Event: {}", e.subject);
                    println!("  ID: {}", e.id);
                    println!("  Detail: {}", e.detail);
                    println!("  Timestamp: {}", e.timestamp);
                    Ok(())
                }
                None => {
                    eprintln!("Event not found");
                    process::exit(1);
                }
            }
        }
        "status" => {
            println!("System Monitor Status:");
            println!("  Name: {}", monitor.name);
            println!("  Monitors: {}", monitor.monitor_count());
            println!("  Events: {}", monitor.event_count());
            Ok(())
        }
        _ => {
            eprintln!("Unknown command: {}", args[1]);
            process::exit(1);
        }
    };

    result
}
