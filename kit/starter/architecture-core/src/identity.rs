use std::fmt::{Display, Formatter, Write};

/// Identificador público determinista. Su formato es provisional y versionable.
#[derive(Debug, Clone, Hash, Eq, PartialEq, Ord, PartialOrd)]
pub struct StableId(String);

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum IdentityError {
    EmptyParts,
    InvalidPart,
}

impl Display for IdentityError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::EmptyParts => f.write_str("identity requires components"),
            IdentityError::InvalidPart => f.write_str("identity component is blank or contains NUL"),
        }
    }
}

impl std::error::Error for IdentityError {}

impl StableId {
    pub fn from_parts(parts: &[&str]) -> Result<Self, IdentityError> {
        if parts.is_empty() {
            return Err(IdentityError::EmptyParts);
        }
        let mut key = String::from("v1|");
        for value in parts {
            if value.trim().is_empty() || value.contains('\0') {
                return Err(IdentityError::InvalidPart);
            }
            // Longitud en bytes evita colisiones con delimitadores presentes en el texto.
            write!(&mut key, "{}:{}", value.len(), value).expect("string write cannot fail");
        }
        Ok(Self(key))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for StableId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identidades_con_distintas_particiones_no_colisionan() {
        let a = StableId::from_parts(&["ab", "c"]).unwrap();
        let b = StableId::from_parts(&["a", "bc"]).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn misma_entrada_da_misma_identidad() {
        let a = StableId::from_parts(&["ws", "class", "a.ts", "A"]).unwrap();
        let b = StableId::from_parts(&["ws", "class", "a.ts", "A"]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn componentes_vacios_se_rechazan() {
        assert_eq!(StableId::from_parts(&[" "]), Err(IdentityError::InvalidPart));
    }
}
