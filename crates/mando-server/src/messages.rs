//! The sentences the server says, in both languages the product speaks.
//!
//! The panel is translated by `web/i18n.js`, and that module cannot own these
//! strings: they are produced by the server, and a browser is not the place where a
//! server sentence is decided. So they live here — one table, one column per locale
//! — and the panel paints exactly what it receives. There is no second copy of them
//! in the frontend, which is what keeps a message from existing in two languages at
//! once in two different files.
//!
//! The language is not negotiated per request. It is the one stored in
//! `config.toml`, the same setting the panel writes and the phone reads: it is
//! already validated when it is written (a language the dictionary cannot speak is
//! refused with a `400`) and normalised when it is loaded, so a message can never
//! leave in a language nobody chose. `Accept-Language` would report the browser's
//! own locale instead of the panel's choice, and a query parameter or socket
//! argument would be a second claim to trust on every route and every socket.
//!
//! Both columns carry a line for every variant of [`Message`], and a value that
//! names a language this table does not carry falls back to Spanish: the fallback
//! lives in [`Locale::from_setting`], not in each route.

use crate::config::DEFAULT_LANGUAGE;

/// The language a sentence is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    /// Spanish of Spain: the product's voice, and the fallback for everything else.
    Spanish,
    /// English.
    English,
}

impl Locale {
    /// What a machine that stored nothing speaks, and where an unknown value lands.
    pub const DEFAULT: Self = Self::Spanish;

    /// The locale `setting` names, or [`Locale::DEFAULT`] when it names none this
    /// table carries.
    ///
    /// The stored value is already restricted to [`crate::config::LANGUAGES`], so
    /// the second half of this match is a guard rather than the usual path: a file
    /// edited by hand, or a value from a build that knew a third language, still
    /// produces a sentence instead of nothing.
    #[must_use]
    pub fn from_setting(setting: &str) -> Self {
        match setting {
            "en" => Self::English,
            // `DEFAULT_LANGUAGE` and everything unknown, including an empty value.
            _ => Self::DEFAULT,
        }
    }

    /// The code this locale is stored as, the spelling `config.toml` uses.
    ///
    /// One function, so the spelling `es-ES` is never written twice: it is
    /// [`crate::config::DEFAULT_LANGUAGE`] and it is what the panel's dictionary
    /// calls its first column.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Spanish => DEFAULT_LANGUAGE,
            Self::English => "en",
        }
    }
}

/// One sentence the server answers with.
///
/// The payloads are the two values that move inside a sentence: the identifier of a
/// layout a write named and the number of a pad. Nothing else is interpolated, so a
/// message can never be assembled from fragments by a caller and lose its wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The request body was not the shape the route reads.
    InvalidBody,
    /// A layout identifier that could never name a file.
    InvalidLayoutId,
    /// A layout name that carries nothing once trimmed.
    BlankLayoutName,
    /// No layout with that identifier exists.
    LayoutNotFound,
    /// The layout could not be written to its file.
    LayoutNotSaved,
    /// The layout file could not be deleted.
    LayoutNotDeleted,
    /// The layout is applied but the file did not keep it.
    LayoutNotSurvivingRestart,
    /// A write named a layout the catalogue cannot serve.
    LayoutUnknown(String),
    /// The global defaults are applied but the file did not keep them.
    SettingsNotSurvivingRestart,
    /// A reset was refused, and the file holds everything it was asked to forget.
    ResetNotSaved,
    /// A stop was asked for from somewhere other than a local client.
    ShutdownNotLocal,
    /// The pad a settings write named is not connected.
    ClientNotFound,
    /// The language a write named has no column in the dictionary.
    LanguageNotAvailable(String),
    /// A device name longer than the card can show.
    NameTooLong,
    /// A device name that carries control characters.
    NameWithControlCharacters,
    /// A device name that would draw nothing.
    NameInvisible,
    /// The name is live but the file did not keep it.
    NameNotSaved,
    /// The name has no fingerprint to be remembered against.
    NameWithoutDevice,
    /// The greeting a pad receives when its socket opens.
    Greeting(u8),
}

impl Message {
    /// This sentence in `locale`.
    ///
    /// Takes the message by value: rendering one consumes it, which is what keeps a
    /// caller from holding a sentence in the wrong language beside the error it
    /// already answered with.
    #[must_use]
    pub fn text(self, locale: Locale) -> String {
        match locale {
            Locale::Spanish => self.spanish(),
            Locale::English => self.english(),
        }
    }

    /// The column the product speaks in.
    fn spanish(self) -> String {
        match self {
            Self::InvalidBody => "Body inválido".to_owned(),
            Self::InvalidLayoutId => "Identificador de layout inválido".to_owned(),
            Self::BlankLayoutName => "El nombre del layout no puede estar vacío".to_owned(),
            Self::LayoutNotFound => "Layout no encontrado".to_owned(),
            Self::LayoutNotSaved => "No se pudo guardar el layout".to_owned(),
            Self::LayoutNotDeleted => "No se pudo borrar el layout".to_owned(),
            Self::LayoutNotSurvivingRestart => {
                "No se pudo guardar el layout: no sobrevivirá a un reinicio".to_owned()
            }
            Self::LayoutUnknown(id) => format!("El layout {id} no existe"),
            Self::SettingsNotSurvivingRestart => {
                "No se pudieron guardar los ajustes: no sobrevivirán a un reinicio".to_owned()
            }
            Self::ResetNotSaved => {
                "No se pudo guardar el cambio: no se ha olvidado nada".to_owned()
            }
            Self::ShutdownNotLocal => "Solo un cliente de este equipo puede parar Mando".to_owned(),
            Self::ClientNotFound => "Cliente no encontrado".to_owned(),
            Self::LanguageNotAvailable(language) => {
                format!("El idioma {language} no está disponible")
            }
            Self::NameTooLong => "El nombre no puede tener más de 24 caracteres".to_owned(),
            Self::NameWithControlCharacters => {
                "El nombre contiene caracteres no válidos".to_owned()
            }
            Self::NameInvisible => "El nombre no puede quedar vacío".to_owned(),
            Self::NameNotSaved => {
                "No se pudo guardar el nombre: no sobrevivirá a un reinicio".to_owned()
            }
            Self::NameWithoutDevice => {
                "El nombre se aplica solo a esta sesión: el dispositivo aún no se ha identificado"
                    .to_owned()
            }
            Self::Greeting(number) => format!("Conectado como Mando {number}"),
        }
    }

    /// The faithful translation of [`Self::spanish`], never a rewrite.
    fn english(self) -> String {
        match self {
            Self::InvalidBody => "Invalid body".to_owned(),
            Self::InvalidLayoutId => "Invalid layout identifier".to_owned(),
            Self::BlankLayoutName => "The layout name cannot be empty".to_owned(),
            Self::LayoutNotFound => "Layout not found".to_owned(),
            Self::LayoutNotSaved => "The layout could not be saved".to_owned(),
            Self::LayoutNotDeleted => "The layout could not be deleted".to_owned(),
            Self::LayoutNotSurvivingRestart => {
                "The layout could not be saved: it will not survive a restart".to_owned()
            }
            Self::LayoutUnknown(id) => format!("The layout {id} does not exist"),
            Self::SettingsNotSurvivingRestart => {
                "The settings could not be saved: they will not survive a restart".to_owned()
            }
            Self::ResetNotSaved => {
                "The change could not be saved: nothing was forgotten".to_owned()
            }
            Self::ShutdownNotLocal => "Only a client on this machine can stop Mando".to_owned(),
            Self::ClientNotFound => "Client not found".to_owned(),
            Self::LanguageNotAvailable(language) => {
                format!("The language {language} is not available")
            }
            Self::NameTooLong => "The name cannot be longer than 24 characters".to_owned(),
            Self::NameWithControlCharacters => "The name contains invalid characters".to_owned(),
            Self::NameInvisible => "The name cannot be left empty".to_owned(),
            Self::NameNotSaved => {
                "The name could not be saved: it will not survive a restart".to_owned()
            }
            Self::NameWithoutDevice => {
                "The name applies to this session only: the device has not identified itself yet"
                    .to_owned()
            }
            Self::Greeting(number) => format!("Connected as Mando {number}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Locale, Message};

    #[test]
    fn a_language_the_table_cannot_speak_falls_back_to_spanish() {
        // Red environment: map anything but `en` to English, or return a third
        // arm, and a file edited by hand answers a panel in a language it never
        // offered.
        assert_eq!(Locale::from_setting("en"), Locale::English);
        for setting in ["es-ES", "", "fr", "EN", "en-GB", "xx"] {
            assert_eq!(
                Locale::from_setting(setting),
                Locale::Spanish,
                "{setting:?} is not a language this table speaks"
            );
        }
    }

    #[test]
    fn every_message_says_something_in_both_columns() {
        // Red environment: leave a variant out of one column and it cannot compile;
        // give one the same sentence in both and this test stops proving the
        // translation happened.
        let messages = [
            Message::InvalidBody,
            Message::InvalidLayoutId,
            Message::BlankLayoutName,
            Message::LayoutNotFound,
            Message::LayoutNotSaved,
            Message::LayoutNotDeleted,
            Message::LayoutNotSurvivingRestart,
            Message::LayoutUnknown("racing".to_owned()),
            Message::SettingsNotSurvivingRestart,
            Message::ResetNotSaved,
            Message::ShutdownNotLocal,
            Message::ClientNotFound,
            Message::LanguageNotAvailable("fr".to_owned()),
            Message::NameTooLong,
            Message::NameWithControlCharacters,
            Message::NameInvisible,
            Message::NameNotSaved,
            Message::NameWithoutDevice,
            Message::Greeting(2),
        ];
        for message in messages {
            let spanish = message.clone().text(Locale::Spanish);
            let english = message.text(Locale::English);
            assert!(!spanish.is_empty(), "{spanish:?} says nothing");
            assert!(!english.is_empty(), "{english:?} says nothing");
            assert_ne!(
                spanish, english,
                "{spanish:?} was not translated: both columns say the same"
            );
        }
    }

    #[test]
    fn a_sentence_carries_the_value_it_names() {
        // Red environment: format the identifier once and answer every unknown
        // layout with the same sentence, which is the lie the panel would show.
        assert_eq!(
            Message::LayoutUnknown("racing".to_owned()).text(Locale::Spanish),
            "El layout racing no existe"
        );
        assert_eq!(
            Message::LayoutUnknown("racing".to_owned()).text(Locale::English),
            "The layout racing does not exist"
        );
        assert_eq!(
            Message::Greeting(3).text(Locale::Spanish),
            "Conectado como Mando 3"
        );
        assert_eq!(
            Message::Greeting(3).text(Locale::English),
            "Connected as Mando 3"
        );
        assert_eq!(Locale::English.code(), "en");
        assert_eq!(Locale::Spanish.code(), "es-ES");
    }
}
