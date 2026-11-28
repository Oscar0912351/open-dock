use serde::ser::{SerializeStruct, Serializer};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Konfigurationen kunne ikke gemmes")]
    ConfigWrite(#[source] std::io::Error),
    #[error("Widget findes ikke")]
    WidgetNotFound,
    #[error("Størrelsen er ikke tilladt for denne widget")]
    SizeNotAllowed,
    #[error("Netværksfejl")]
    Network(#[source] reqwest::Error),
    #[error("Windows-fejl: {0}")]
    Win(#[from] windows::core::Error),
    #[error("Tauri-fejl: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Filhandling mislykkedes: {0}")]
    Io(#[from] std::io::Error),
    #[error("Data kunne ikke læses: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    InvalidInput(String),
    #[error("{0}")]
    Other(String),
}

impl AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::ConfigWrite(_) => "config_write",
            Self::WidgetNotFound => "widget_not_found",
            Self::SizeNotAllowed => "size_not_allowed",
            Self::Network(_) => "network",
            Self::Win(_) => "win",
            Self::Tauri(_) => "tauri",
            Self::Io(_) => "io",
            Self::Json(_) => "json",
            Self::InvalidInput(_) => "invalid_input",
            Self::Other(_) => "other",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("code", self.code())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::AppError;

    #[test]
    fn serializes_a_stable_danish_error() {
        let value = serde_json::to_value(AppError::WidgetNotFound).unwrap();
        assert_eq!(value["code"], "widget_not_found");
        assert_eq!(value["message"], "Widget findes ikke");
    }

    #[test]
    fn serializes_io_error_with_danish_prefix() {
        let err = AppError::from(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "filen findes ikke",
        ));
        let value = serde_json::to_value(err).unwrap();
        assert_eq!(value["code"], "io");
        assert!(value["message"]
            .as_str()
            .unwrap()
            .starts_with("Filhandling mislykkedes: "));
    }

    #[test]
    fn serializes_json_error_with_danish_prefix() {
        let err = serde_json::from_str::<serde_json::Value>("{ugyldig")
            .err()
            .unwrap();
        let value = serde_json::to_value(AppError::from(err)).unwrap();
        assert_eq!(value["code"], "json");
        assert!(value["message"]
            .as_str()
            .unwrap()
            .starts_with("Data kunne ikke læses: "));
    }

    #[test]
    fn serializes_invalid_input_as_passthrough_message() {
        let value =
            serde_json::to_value(AppError::InvalidInput("Ukendt mappetype".into())).unwrap();
        assert_eq!(value["code"], "invalid_input");
        assert_eq!(value["message"], "Ukendt mappetype");
    }
}

/// Wire-formatet for AppError mod frontend: `{ code, message }`.
/// Bruges både af Serialize-implementeringen og af specta-typen, så
/// kommandoer der fejler rejecter med præcis denne form.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppErrorPayload {
    pub code: String,
    pub message: String,
}

impl specta::Type for AppError {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <AppErrorPayload as specta::Type>::definition(types)
    }
}
