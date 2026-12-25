use monselect_core::{
    monitors::{IfMissing, MonitorId, MonitorMatch, MonitorRegistry},
    rules::RuleSet,
    win32::Rect,
};
use std::collections::HashMap;

// Misma preparación de Bootstrap, sin ejecutar Update/Save ni crear archivos.
pub fn prepare(mut set: RuleSet, registry: &MonitorRegistry) -> Result<RuleSet, &'static str> {
    for (_, declared) in &mut set.monitors {
        let resolution = registry.resolve_detailed(
            &MonitorId(declared.path.clone()),
            IfMissing::Skip,
            Rect::default(),
        );
        if resolution.matched == MonitorMatch::StableKey {
            declared.path = resolution.monitor.unwrap().id.0;
        }
    }
    if set.version >= 2 {
        return Ok(set);
    }
    let mut rects = HashMap::new();
    let mut duplicate = false;
    for rule in &set.rules {
        let Some(rect) = rule.place.rect else {
            continue;
        };
        let Some(alias) = rule
            .place
            .monitor_aliases
            .first()
            .and_then(|a| set.monitor(a))
        else {
            return Ok(set);
        };
        let Some(monitor) = registry.resolve(
            &MonitorId(alias.path.clone()),
            IfMissing::Skip,
            Rect::default(),
        ) else {
            return Ok(set);
        };
        if rects
            .insert(
                rule.name.clone(),
                rect.translate(
                    monitor.bounds.left.wrapping_neg(),
                    monitor.bounds.top.wrapping_neg(),
                ),
            )
            .is_some()
        {
            duplicate = true;
        }
    }
    if duplicate {
        return Err("No se pueden migrar reglas con rect y nombre duplicado");
    }
    set.version = 2;
    for rule in &mut set.rules {
        if let Some(rect) = rects.get(&rule.name) {
            rule.place.rect = Some(*rect);
        }
    }
    Ok(set)
}
