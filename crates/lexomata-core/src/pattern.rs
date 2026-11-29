//! Patrones de lectura de las transiciones de autómatas finitos.
//!
//! El campo `symbol` de una regla FA ya no es un único carácter: es un patrón
//! que se lee carácter a carácter, al estilo de JFLAP (`ENE`, `000`), y que
//! admite clases de caracteres (`[0-9]`, `[A-Z]`, `[AxB]`).
//!
//! Gramática (ver `specs/04-AUTOMATA-ENGINE-SPEC.md`, §Patrones):
//!
//! ```text
//! patrón := átomo+
//! átomo  := literal | '\' cualquier | '[' elemento+ ']'
//! elemento := carácter | carácter '-' carácter | '\' cualquier
//! ```
//!
//! - Un patrón de **un solo carácter** siempre es literal (`[`, `\` o `,`
//!   siguen funcionando como antes).
//! - `\` escapa el siguiente carácter: `\[`, `\]`, `\\`, `\-`.
//! - Dentro de una clase, `-` es literal si va al principio o al final.
//! - Un `]` suelto fuera de una clase es literal.
//! - La coma no tiene significado especial: cada regla es un patrón propio.

use std::collections::BTreeSet;
use std::fmt;

/// Máximo de caracteres distintos que puede describir una clase.
pub const MAX_CLASS_SIZE: usize = 1024;

/// Un átomo consume exactamente un carácter de la entrada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Atom {
    /// Carácter literal.
    Char(char),
    /// Clase de caracteres: rangos inclusivos, ordenados y fusionados.
    Class(Vec<(char, char)>),
}

impl Atom {
    /// `true` si el átomo acepta `c`.
    pub fn matches(&self, c: char) -> bool {
        match self {
            Self::Char(expected) => *expected == c,
            Self::Class(ranges) => ranges.iter().any(|(lo, hi)| *lo <= c && c <= *hi),
        }
    }

    /// `true` si existe algún carácter aceptado por ambos átomos.
    pub fn intersects(&self, other: &Atom) -> bool {
        match (self, other) {
            (Self::Char(a), _) => other.matches(*a),
            (_, Self::Char(b)) => self.matches(*b),
            (Self::Class(left), Self::Class(right)) => left.iter().any(|(a_lo, a_hi)| {
                right
                    .iter()
                    .any(|(b_lo, b_hi)| a_lo <= b_hi && b_lo <= a_hi)
            }),
        }
    }

    /// Caracteres que acepta el átomo.
    pub fn chars(&self) -> Vec<char> {
        match self {
            Self::Char(c) => vec![*c],
            Self::Class(ranges) => ranges.iter().flat_map(|(lo, hi)| *lo..=*hi).collect(),
        }
    }
}

/// Patrón ya analizado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    atoms: Vec<Atom>,
    /// Texto fuente de cada átomo, para etiquetas legibles.
    sources: Vec<String>,
}

/// Error de sintaxis de un patrón.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError {
    pub message: String,
}

impl PatternError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PatternError {}

impl Pattern {
    /// Analiza un patrón. El texto vacío no es un patrón (es ε).
    pub fn parse(source: &str) -> Result<Self, PatternError> {
        let chars: Vec<char> = source.chars().collect();

        match chars.as_slice() {
            [] => return Err(PatternError::new("el patrón está vacío")),
            [only] => {
                return Ok(Self {
                    atoms: vec![Atom::Char(*only)],
                    sources: vec![only.to_string()],
                })
            }
            _ => {}
        }

        let mut atoms = Vec::new();
        let mut sources = Vec::new();
        let mut index = 0;

        while index < chars.len() {
            let start = index;
            match chars[index] {
                '\\' => {
                    let Some(&escaped) = chars.get(index + 1) else {
                        return Err(PatternError::new(
                            "termina en '\\'; escribe '\\\\' para una barra literal",
                        ));
                    };
                    atoms.push(Atom::Char(escaped));
                    index += 2;
                }
                '[' => {
                    let (atom, next) = parse_class(&chars, index + 1)?;
                    atoms.push(atom);
                    index = next;
                }
                other => {
                    atoms.push(Atom::Char(other));
                    index += 1;
                }
            }
            sources.push(chars[start..index].iter().collect());
        }

        Ok(Self { atoms, sources })
    }

    /// Número de caracteres que consume el patrón.
    pub fn len(&self) -> usize {
        self.atoms.len()
    }

    /// Un patrón válido nunca está vacío.
    pub fn is_empty(&self) -> bool {
        self.atoms.is_empty()
    }

    /// Átomos en orden de lectura.
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// Texto fuente del átomo `index`.
    pub fn atom_source(&self, index: usize) -> &str {
        self.sources.get(index).map(String::as_str).unwrap_or("")
    }

    /// Texto fuente de los primeros `count` átomos.
    pub fn prefix_source(&self, count: usize) -> String {
        self.sources.iter().take(count).cloned().collect()
    }

    /// `true` si el átomo en `index` acepta `c`.
    pub fn matches_at(&self, index: usize, c: char) -> bool {
        self.atoms.get(index).is_some_and(|atom| atom.matches(c))
    }

    /// `true` si el patrón es un único carácter literal (el caso clásico).
    pub fn is_single_char(&self) -> bool {
        matches!(self.atoms.as_slice(), [Atom::Char(_)])
    }

    /// `true` si el patrón consume un único carácter (literal o clase).
    pub fn is_single_atom(&self) -> bool {
        self.atoms.len() == 1
    }

    /// Todos los caracteres que puede leer el patrón en cualquier posición.
    pub fn alphabet(&self) -> BTreeSet<char> {
        self.atoms.iter().flat_map(Atom::chars).collect()
    }

    /// `true` si dos patrones que salen del mismo estado pueden avanzar a la
    /// vez sobre la misma entrada: coinciden posición a posición en toda la
    /// longitud común. Es la noción de no determinismo de JFLAP (`AB` y `A`
    /// chocan; `AB` y `AC` no).
    pub fn conflicts_with(&self, other: &Pattern) -> bool {
        self.atoms
            .iter()
            .zip(other.atoms.iter())
            .all(|(left, right)| left.intersects(right))
    }
}

fn parse_class(chars: &[char], mut index: usize) -> Result<(Atom, usize), PatternError> {
    let mut items: Vec<(char, char)> = Vec::new();

    loop {
        let Some(&current) = chars.get(index) else {
            return Err(PatternError::new("falta ']' para cerrar la clase"));
        };

        if current == ']' {
            if items.is_empty() {
                return Err(PatternError::new("la clase '[]' está vacía"));
            }
            index += 1;
            break;
        }

        let (low, after_low) = read_class_char(chars, index)?;

        let dash_follows = chars.get(after_low) == Some(&'-')
            && chars.get(after_low + 1).is_some_and(|c| *c != ']');

        if dash_follows {
            let (high, after_high) = read_class_char(chars, after_low + 1)?;
            if low > high {
                return Err(PatternError::new(format!(
                    "el rango '{low}-{high}' está invertido"
                )));
            }
            items.push((low, high));
            index = after_high;
        } else {
            items.push((low, low));
            index = after_low;
        }
    }

    let ranges = merge_ranges(items);
    let size: usize = ranges
        .iter()
        .map(|(lo, hi)| (*hi as usize) - (*lo as usize) + 1)
        .sum();
    if size > MAX_CLASS_SIZE {
        return Err(PatternError::new(format!(
            "la clase describe {size} caracteres; el máximo es {MAX_CLASS_SIZE}"
        )));
    }

    Ok((Atom::Class(ranges), index))
}

fn read_class_char(chars: &[char], index: usize) -> Result<(char, usize), PatternError> {
    match chars.get(index) {
        Some('\\') => match chars.get(index + 1) {
            Some(escaped) => Ok((*escaped, index + 2)),
            None => Err(PatternError::new("falta ']' para cerrar la clase")),
        },
        Some(c) => Ok((*c, index + 1)),
        None => Err(PatternError::new("falta ']' para cerrar la clase")),
    }
}

fn merge_ranges(mut items: Vec<(char, char)>) -> Vec<(char, char)> {
    items.sort();
    let mut merged: Vec<(char, char)> = Vec::new();
    for (lo, hi) in items {
        match merged.last_mut() {
            Some((_, last_hi)) if (lo as u32) <= (*last_hi as u32).saturating_add(1) => {
                if hi > *last_hi {
                    *last_hi = hi;
                }
            }
            _ => merged.push((lo, hi)),
        }
    }
    merged
}

/// Escribe un conjunto de caracteres como el patrón más corto que lo acepta:
/// `a` para uno solo, `[0-9]` o `[abx]` para varios. Las corridas de tres o
/// más caracteres consecutivos se compactan en rangos.
pub fn chars_to_pattern(chars: &BTreeSet<char>) -> String {
    let items: Vec<char> = chars.iter().copied().collect();
    if let [only] = items.as_slice() {
        return only.to_string();
    }

    let mut out = String::from("[");
    let mut index = 0;
    while index < items.len() {
        let start = items[index];
        let mut end_index = index;
        while end_index + 1 < items.len()
            && (items[end_index + 1] as u32) == (items[end_index] as u32) + 1
        {
            end_index += 1;
        }
        let run = end_index - index + 1;
        if run >= 3 {
            push_class_char(&mut out, start);
            out.push('-');
            push_class_char(&mut out, items[end_index]);
        } else {
            for c in &items[index..=end_index] {
                push_class_char(&mut out, *c);
            }
        }
        index = end_index + 1;
    }
    out.push(']');
    out
}

fn push_class_char(out: &mut String, c: char) {
    if matches!(c, '\\' | ']' | '-' | '[') {
        out.push('\\');
    }
    out.push(c);
}

/// Caracteres del alfabeto que describe un texto: el patrón expandido si es
/// válido; si no, sus caracteres tal cual.
pub fn alphabet_of(source: &str) -> BTreeSet<char> {
    match Pattern::parse(source) {
        Ok(pattern) => pattern.alphabet(),
        Err(_) => source.chars().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(source: &str) -> Pattern {
        Pattern::parse(source).unwrap_or_else(|error| panic!("{source}: {error}"))
    }

    fn error(source: &str) -> String {
        Pattern::parse(source).expect_err(source).message
    }

    #[test]
    fn single_characters_are_always_literal() {
        for source in ["a", "[", "]", "\\", ",", "-", "ε"] {
            let pattern = parse(source);
            assert!(pattern.is_single_char(), "{source}");
            assert!(pattern.matches_at(0, source.chars().next().unwrap_or_default()));
        }
    }

    #[test]
    fn strings_consume_one_character_per_atom() {
        let pattern = parse("ENE");
        assert_eq!(pattern.len(), 3);
        assert!(pattern.matches_at(0, 'E'));
        assert!(pattern.matches_at(1, 'N'));
        assert!(!pattern.matches_at(1, 'E'));
        assert_eq!(parse("000").len(), 3);
    }

    #[test]
    fn ranges_and_sets() {
        let digits = parse("[0-9]");
        assert!(digits.is_single_atom());
        assert!(!digits.is_single_char());
        assert!(digits.matches_at(0, '0') && digits.matches_at(0, '9'));
        assert!(!digits.matches_at(0, 'a'));

        let set = parse("[AxB]");
        for c in ['A', 'x', 'B'] {
            assert!(set.matches_at(0, c));
        }
        assert!(!set.matches_at(0, 'b'));

        let mixed = parse("[a-cX0-2]");
        assert_eq!(mixed.alphabet().len(), 7);
    }

    #[test]
    fn classes_combine_with_literals() {
        let pattern = parse("2[0-3]:");
        assert_eq!(pattern.len(), 3);
        assert!(pattern.matches_at(1, '3'));
        assert!(!pattern.matches_at(1, '4'));
        assert_eq!(pattern.atom_source(1), "[0-3]");
        assert_eq!(pattern.prefix_source(2), "2[0-3]");
    }

    #[test]
    fn dash_is_literal_at_the_edges() {
        let leading = parse("[-a]");
        assert!(leading.matches_at(0, '-') && leading.matches_at(0, 'a'));
        let trailing = parse("[a-]");
        assert!(trailing.matches_at(0, '-') && trailing.matches_at(0, 'a'));
        assert!(!trailing.matches_at(0, 'b'));
    }

    #[test]
    fn escapes_make_metacharacters_literal() {
        let pattern = parse("\\[0\\]");
        assert_eq!(pattern.len(), 3);
        assert!(pattern.matches_at(0, '['));
        assert!(pattern.matches_at(2, ']'));

        let in_class = parse("[\\]\\-\\\\]");
        assert_eq!(in_class.alphabet(), BTreeSet::from([']', '-', '\\']));

        let comma = parse("a\\,b");
        assert_eq!(comma.len(), 3);
        assert!(comma.matches_at(1, ','));
        assert_eq!(parse("a,b").len(), 3);
    }

    #[test]
    fn syntax_errors_are_descriptive() {
        assert!(error("[0-9").contains("']'"));
        assert!(error("a[]").contains("vacía"));
        assert!(error("[9-0]").contains("invertido"));
        assert!(error("ab\\").contains("termina"));
        assert!(error("[\u{0}-\u{FFFF}]").contains("máximo"));
        assert!(Pattern::parse("").is_err());
    }

    #[test]
    fn conflicts_follow_jflap_prefix_rule() {
        let conflict = |a: &str, b: &str| parse(a).conflicts_with(&parse(b));

        assert!(conflict("a", "a"));
        assert!(conflict("A", "AB"));
        assert!(conflict("[0-9]", "5"));
        assert!(conflict("[0-5]", "[5-9]"));
        assert!(!conflict("AB", "AC"));
        assert!(!conflict("[0-4]", "[5-9]"));
        assert!(!conflict("ENE", "FEB"));
    }

    #[test]
    fn chars_to_pattern_compacts_runs() {
        let digits: BTreeSet<char> = ('0'..='9').collect();
        assert_eq!(chars_to_pattern(&digits), "[0-9]");
        assert_eq!(chars_to_pattern(&BTreeSet::from(['a'])), "a");
        assert_eq!(chars_to_pattern(&BTreeSet::from(['a', 'b'])), "[ab]");
        assert_eq!(
            chars_to_pattern(&BTreeSet::from(['-', ']', 'z'])),
            "[\\-\\]z]"
        );

        let mut set: BTreeSet<char> = ('A'..='C').collect();
        set.insert('x');
        let roundtrip = parse(&chars_to_pattern(&set));
        assert_eq!(roundtrip.alphabet(), set);
    }
}
