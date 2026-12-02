fn main() {
    let mut args = std::env::args().skip(1);
    let mut unregister = false;
    let mut dll = None;
    for arg in &mut args {
        if arg == "--unregister" {
            unregister = true;
        } else {
            dll = Some(arg);
        }
    }
    let result = if unregister {
        lightguard_drag_hook::registration::unregister()
    } else {
        let Some(dll) = dll else {
            eprintln!("usage: hookctl [--unregister] <path-to-lightguard_drag_hook.dll>");
            std::process::exit(2);
        };
        lightguard_drag_hook::registration::register_with_path(std::path::Path::new(&dll))
    };
    match result {
        Ok(()) => println!("{}", if unregister { "unregistered" } else { "registered" }),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}