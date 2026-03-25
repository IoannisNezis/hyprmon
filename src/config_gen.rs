use crate::monitor::Monitor;

/// Generate hyprland.conf monitor= lines from current state.
pub fn generate_config(monitors: &[Monitor]) -> String {
    let mut lines = Vec::new();
    for mon in monitors {
        if mon.enabled {
            let mut line = format!(
                "monitor = {},{}x{}@{:.2},{}x{},{:.2}",
                mon.name, mon.width, mon.height, mon.refresh_rate, mon.x, mon.y, mon.scale,
            );
            if mon.transform != 0 {
                line.push_str(&format!(",transform,{}", mon.transform));
            }
            lines.push(line);
        } else {
            lines.push(format!("monitor = {},disable", mon.name));
        }
    }
    lines.join("\n")
}
