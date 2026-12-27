//! The placeholders a file itself declares ([`forge_core::template::Hole`]), beside the closed lists of
//! [`forge_core::holes!`].

/// A placeholder naming what the file declares; the loader refuses a name it does not.
macro_rules! names {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
            pub struct $name(String);

            impl $name {
                /// The name.
                pub fn as_str(&self) -> &str {
                    &self.0
                }
            }

            impl forge_core::template::Hole for $name {
                fn parse(name: &str) -> Result<$name, String> {
                    Ok($name(name.to_owned()))
                }
            }
        )+
    };
}

pub(crate) use names;
