//! The two ways a place's placeholders are given ([`forge_core::template::Hole`]): a closed list ([`holes!`]), an enum
//! whoever fills the template matches on, and the names the file itself declares ([`names!`]), which the loader checks.

/// The closed list of placeholders one text takes; `in program`, a text in another language (a file's content), whose
/// braces are its own unless they hold a placeholder, well or badly spelt.
macro_rules! holes {
    (@program $written:ident) => {
        !forge_core::template::means($written, <Self as strum::VariantNames>::VARIANTS.iter().copied())
    };
    ($($(#[$doc:meta])* $name:ident $(in $form:ident)? { $($(#[$each:meta])* $hole:ident),+ $(,)? })+) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
            #[strum(serialize_all = "snake_case")]
            pub enum $name {
                $($(#[$each])* $hole,)+
            }

            impl forge_core::template::Hole for $name {
                fn parse(name: &str) -> Result<$name, String> {
                    forge_core::template::one_of(name)
                }

                $(
                    fn is_text(_before: &str, written: &str) -> bool {
                        $crate::model::holes::holes!(@$form written)
                    }

                    const ESCAPED: bool = true;
                )?
            }
        )+
    };
}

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

pub(crate) use {holes, names};
