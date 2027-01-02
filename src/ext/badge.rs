//! O número sobre um botão da barra de cima: curto, para caber, e a pílula que o contém.

/// Altura da pílula; com um algarismo só ela é um círculo.
pub const HIGH: f32 = 13.0;
const SIDE: f32 = 4.0;
/// Texto que não é número é cortado aqui.
const MOST: usize = 4;

/// `text` em no máximo quatro letras: 999 fica inteiro, 1842 vira «1.8k» e 23400 vira «23k».
pub fn short(text: &str) -> String {
    let Some(n) = text.parse::<u64>().ok().filter(|_| text.bytes().all(|b| b.is_ascii_digit())) else { return text.chars().take(MOST).collect() };
    let of = |unit: u64, letter: char| {
        // arredonda para baixo: nunca diz que há mais do que há
        let tenths = n / (unit / 10);
        if tenths < 100 && tenths % 10 != 0 { format!("{}.{}{letter}", tenths / 10, tenths % 10) } else { format!("{}{letter}", tenths / 10) }
    };
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => of(1_000, 'k'),
        1_000_000..=999_999_999 => of(1_000_000, 'M'),
        _ => "999M".into(),
    }
}

/// Largura da pílula para um texto desta largura, em pontos inteiros: a barra não treme quando o número muda.
pub fn wide(text: f32) -> f32 { (text + 2.0 * SIDE).round().max(HIGH) }

/// O número não cabe no canto de uma aba sem cobrir o desenho: onde a pílula começa e a largura da aba com ela.
/// `first` é a largura da aba sem número; o canto do ícone fica a 15 pontos do fim, e uma palavra, a 6.
pub fn in_tab(first: f32, icon: bool, pill: f32) -> (f32, f32) {
    let start = first - if icon { 15.0 } else { 6.0 };
    (start, (start + pill + 1.0).max(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_widens_and_its_number_never_covers_the_icon() {
        assert_eq!(in_tab(36.0, true, HIGH), (21.0, 36.0), "um algarismo fica como sempre");
        for pill in [13.0, 20.0, 24.0, 30.0] {
            for (first, icon) in [(36.0, true), (70.0, false)] {
                let (start, all) = in_tab(first, icon, pill);
                assert!(start >= first - 15.0 && start + pill < all, "{pill}: {start} {all}");
            }
        }
    }

    #[test]
    fn any_number_fits_in_four_letters() {
        for (n, want) in [("0", "0"), ("7", "7"), ("542", "542"), ("999", "999"), ("1000", "1k"), ("1800", "1.8k"), ("1842", "1.8k"), ("1999", "1.9k"), ("9999", "9.9k"),
            ("10000", "10k"), ("23456", "23k"), ("999999", "999k"), ("1500000", "1.5M"), ("18446744073709551615", "999M")] {
            assert_eq!(short(n), want, "{n}");
        }
        for n in (0..3_000_000u64).step_by(977) { assert!(short(&n.to_string()).chars().count() <= MOST, "{n}"); }
        assert_eq!((short("novidade"), short("é!"), short("")), ("novi".to_string(), "é!".to_string(), String::new()));
    }

    #[test]
    fn one_digit_is_a_circle_and_more_is_wider() {
        assert_eq!((wide(5.0), wide(5.03)), (HIGH, HIGH));
        assert!(wide(20.0) > HIGH && wide(20.0) < 30.0);
    }
}
