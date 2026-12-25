pub const DEFAULT_TAIL_TRUNCATE_MAX: usize = 40;

/// Convierte el índice (base 0) de una fila en el número de prioridad que ve el usuario (base 1).
pub fn index_plus_one(index: usize) -> String {
    (index + 1).to_string()
}

/// Acorta un path o command line largo dejando la COLA visible con `…` adelante.
pub fn tail_truncate(text: &str, max: usize) -> String {
    if text.is_empty() || max == 0 {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_owned();
    }
    if max == 1 {
        return "…".to_owned();
    }
    let tail: String = chars[chars.len() - (max - 1)..].iter().collect();
    format!("…{tail}")
}
