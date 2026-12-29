//! 仅定位外文题名。特殊署名里的复姓、缩写不用于推断新的正文匹配键。
use regex::Regex;
use std::sync::LazyLock;

static ABBREVIATED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^
        (?:(?i:de|da|dos|van|der|la|do)\s+)*\p{Lu}[\p{L}\p{M}'’\-]+
        (?P<compound>\s+(?i:Filho|Neto|Júnior|Junior|Sobrinho))?
        (?P<join>,\s*|\s+)
        (?P<initials>\p{Lu}(?:(?:\.\s*|\s+|-)?\p{Lu}){0,5})
        (?P<particle>\.?\s+(?:da|de|dos|do)(?:\s+\p{Lu}(?:\.\s*\p{Lu})*)?)?
        (?P<end>\.?[,;]|\.)",
    )
    .unwrap()
});

static INVERTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<prefix>(?i:de la|de los|de las)\s+)?\p{Lu}{2,},\s*\p{Lu}[\p{Ll}\p{M}'’\-]+")
        .unwrap()
});

static LEADING_INITIALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:and|y|e|&)\s+)?(?:\p{Lu}\.\s*)+\p{Lu}[\p{L}\p{M}'’\-]+(?P<compound>\s+\p{Lu}[\p{L}\p{M}'’\-]+)?$").unwrap()
});

// 仅连续完整姓名并且有明确末位连接词时，跨过名字或学位中的句点。
static FULL_NAMES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^
        (?:\p{Lu}[\p{L}\p{M}'’¸-]+\s+(?:\p{Lu}\.\s+)?\p{Lu}[\p{L}\p{M}'’-]+
           (?:,\s*(?:\p{Lu}\.){2,4})*,\s*)+
        (?:and|&)\s+\p{Lu}[\p{L}\p{M}'’-]+\s+(?:\p{Lu}\.\s+)?\p{Lu}[\p{L}\p{M}'’-]+
        (?:,\s*(?:\p{Lu}\.){2,4})*\.?\s+",
    )
    .unwrap()
});

fn quoted(text: &str) -> Option<usize> {
    let start = text.find(['“', '"'])?;
    let list = text[..start].trim_end().strip_suffix(',')?;
    if !list.contains(',') {
        return None;
    }
    let mut compound = false;
    for name in list.split(',') {
        let c = LEADING_INITIALS.captures(name.trim())?;
        compound |= c.name("compound").is_some();
    }
    compound.then_some(start)
}

fn inverted(text: &str) -> Option<usize> {
    let first = INVERTED.captures(text)?;
    let mut rest = &text[first[0].len()..];
    if let Some(next) = rest
        .strip_prefix(" y ")
        .or_else(|| rest.strip_prefix(" e "))
    {
        rest = &next[INVERTED.find(next)?.end()..];
    } else {
        first.name("prefix")?;
    }
    rest = rest.strip_prefix('.')?;
    rest.trim_start()
        .starts_with(char::is_uppercase)
        .then_some(text.len() - rest.len())
}

pub(super) fn extended_end(text: &str) -> Option<usize> {
    if let Some(end) = quoted(text).or_else(|| inverted(text)) {
        return Some(end);
    }
    if let Some(names) = FULL_NAMES.find(text) {
        if names.as_str().trim_end().ends_with('.') {
            return Some(names.as_str().trim_end().len());
        }
    }
    let mut rest = text;
    let mut extended = false;
    let mut previous_stop = None;
    loop {
        // 漏逗号时仅接受连续两组“姓, 缩写”，避免把篇名的首词当作下一位作者。
        let person = ABBREVIATED.captures(rest);
        let Some(c) = person.filter(|c| previous_stop.is_none() || c["join"].starts_with(','))
        else {
            return previous_stop.filter(|_| extended && rest.starts_with(char::is_uppercase));
        };
        extended |= previous_stop.is_some()
            || c["end"].ends_with(';')
            || c.name("compound").is_some()
            || c.name("particle").is_some()
            || c["initials"].chars().filter(|ch| ch.is_uppercase()).count() > 4;
        let tail = &rest[c[0].len()..];
        rest = tail.trim_start();
        previous_stop = None;
        if &c["end"] == "." {
            if rest.len() == tail.len() {
                return None;
            }
            let end = text.len() - tail.len();
            if !c["join"].starts_with(',') {
                return (extended && rest.starts_with(char::is_uppercase)).then_some(end);
            }
            previous_stop = Some(end);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::extended_end;

    #[test]
    fn recover_the_title_start_only_after_a_complete_list() {
        for names in [
            "Vidal, R. Mora, P.",
            "Vidal, S. de Ríos, F.",
            "Paz, M, Vera, J. Ríos, R, Lobo, J.",
            "Lima, F. de A.; Silva Filho, M. M.; Cruz, K. T.",
            "Paz, A. A. R. da; Mota, L. A. dos A; Vale, L. L. de S. A.",
            "Lima TSBRD, Soares AS de, Rocha Filho LM.",
            "ÁVILA NETO, H. L.; CASTRO, F. C.; SILVA, M. A.",
            "SILVA, Ana y FERREIRA, Maria.",
            "DE LA FUENTE, Lucía.",
            "Ann R. Smith, M.D., and James L. Ray, M.D., M.P.H.",
            "Lucía Peña, Mary Clark, and Pedro Silva.",
        ] {
            let text = format!("{names} Trade networks and regions. Example Journal");
            assert_eq!(extended_end(&text), Some(names.len()), "{text}");
        }
        let text = "A. M. León García, L. Cruz, and R. Ávila, “Trade networks. Regional shocks,” Example Journal";
        assert_eq!(
            &text[extended_end(text).unwrap()..],
            "“Trade networks. Regional shocks,” Example Journal"
        );
    }

    #[test]
    fn ordinary_names_and_ambiguous_title_words_keep_the_normal_path() {
        for text in [
            "King A, Park B. The changing market. Local Studies",
            "Mora, J. Regional trade, shocks and cities. Example Journal",
            "Lee, A. Market Power, International Review",
            "Lima, A.; Silva, B. (2019). Trade networks. Example Journal",
            "Ramos Filho LM, et al. New evidence. Example Journal",
            "Vieira J, Rojas, D. and Souza, A. Firm size. Example Journal",
            "Hale, I.; Silva, Y., Unknown. New evidence. Example Journal",
            "Borges AC; Maia KL. 2018. Trade networks. Example Journal",
            "DE LA FUENTE, Lucía, 2020. Firm size. Example Journal",
            "García, Ana y compañeros. Mobility. Journal",
            "A. Brown, “Trial report,” Example Journal",
        ] {
            assert_eq!(extended_end(text), None, "{text}");
        }
    }
}
