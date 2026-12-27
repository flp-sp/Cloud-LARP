use std::io::Read;

/// Mascara uma senha para exibição em `clarp index`.
pub fn mask_secret(_secret: &str) -> String {
    "********".to_string()
}

/// Remove o sufixo CIDR (`/24`) de um endereço IPv4 retornado pelo EasyTier.
pub fn strip_prefix_len(ipv4: &str) -> String {
    ipv4.split('/').next().unwrap_or(ipv4).trim().to_string()
}

/// Formata um timestamp Unix (segundos) como `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_timestamp(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

/// Algoritmo de Howard Hinnant: dias desde 1970-01-01 -> (ano, mês, dia).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Lê um valor de argumento; se for `-`, lê da entrada padrão e remove espaços/quebras nas pontas.
pub fn read_value_or_stdin(raw: &str) -> Result<String, String> {
    if raw == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("Falha ao ler da entrada padrão: {e}"))?;
        Ok(buf.trim().to_string())
    } else {
        Ok(raw.trim().to_string())
    }
}

#[cfg(unix)]
pub fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(unix))]
pub fn is_root() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(format_timestamp(1_700_000_000), "2023-11-14 22:13:20 UTC");
        // 2024 é bissexto
        assert_eq!(format_timestamp(1_709_164_800), "2024-02-29 00:00:00 UTC");
    }

    #[test]
    fn strips_cidr_suffix() {
        assert_eq!(strip_prefix_len("10.126.126.7/24"), "10.126.126.7");
        assert_eq!(strip_prefix_len("10.126.126.7"), "10.126.126.7");
        assert_eq!(strip_prefix_len(""), "");
    }

    #[test]
    fn mask_hides_secret() {
        let secret = "super-secret-123";
        let masked = mask_secret(secret);
        assert!(!masked.contains(secret));
        assert_eq!(masked, "********");
    }
}
