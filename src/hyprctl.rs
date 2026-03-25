use crate::monitor::Monitor;
use tokio::process::Command;

/// Fetch all monitors from hyprctl.
pub async fn fetch_monitors() -> Result<Vec<Monitor>, String> {
    let output = Command::new("hyprctl")
        .args(["monitors", "-j"])
        .output()
        .await
        .map_err(|e| format!("Failed to run hyprctl: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("JSON parse error: {e}"))?;

    let arr = json.as_array().ok_or("Expected JSON array")?;
    let mut monitors = Vec::with_capacity(arr.len());
    for val in arr {
        monitors.push(Monitor::from_hyprctl_json(val)?);
    }
    Ok(monitors)
}

/// Apply a single monitor configuration via hyprctl keyword.
pub async fn apply_monitor(mon: &Monitor) -> Result<(), String> {
    let arg = if !mon.enabled {
        format!("{},disable", mon.name)
    } else {
        let mut s = format!(
            "{},{}x{}@{:.3},{}x{},{:.2}",
            mon.name, mon.width, mon.height, mon.refresh_rate, mon.x, mon.y, mon.scale,
        );
        if mon.transform != 0 {
            s.push_str(&format!(",transform,{}", mon.transform));
        }
        s
    };

    let output = Command::new("hyprctl")
        .args(["keyword", "monitor", &arg])
        .output()
        .await
        .map_err(|e| format!("hyprctl failed: {e}"))?;

    if !output.status.success() {
        Err(String::from_utf8_lossy(&output.stderr).to_string())
    } else {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if stdout.contains("ok") || stdout.trim().is_empty() {
            Ok(())
        } else {
            // hyprctl sometimes returns errors on stdout
            Err(stdout.to_string())
        }
    }
}

/// Apply all monitor configurations sequentially.
pub async fn apply_all(monitors: Vec<Monitor>) -> Result<(), String> {
    for monitor in &monitors {
        apply_monitor(monitor).await?;
    }
    Ok(())
}
