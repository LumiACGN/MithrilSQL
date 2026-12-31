use keyring::{Entry, Error as KeyringError};

use crate::error::{AppError, AppResult, ErrorCode};

const SERVICE_NAME: &str = "io.mithrilsql.desktop";

fn db_key(conn_id: &str) -> String {
    format!("db:{conn_id}")
}

fn ssh_key(conn_id: &str) -> String {
    format!("ssh:{conn_id}")
}

fn make_entry(account: &str) -> AppResult<Entry> {
    Entry::new(SERVICE_NAME, account).map_err(|e| {
        AppError::new(ErrorCode::KeyringError, "Failed to access OS credential store")
            .with_detail(e.to_string())
    })
}

fn set_secret(account: &str, secret: &str) -> AppResult<()> {
    let entry = make_entry(account)?;
    entry.set_password(secret).map_err(|e| {
        AppError::new(ErrorCode::KeyringError, "Failed to save secret to OS credential store")
            .with_detail(e.to_string())
    })
}

fn get_secret(account: &str) -> AppResult<Option<String>> {
    let entry = make_entry(account)?;
    match entry.get_password() {
        Ok(val) => Ok(Some(val)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(e) => Err(
            AppError::new(ErrorCode::KeyringError, "Failed to read secret from OS credential store")
                .with_detail(e.to_string()),
        ),
    }
}

fn delete_secret(account: &str) -> AppResult<()> {
    let entry = make_entry(account)?;
    match entry.delete_credential() {
        Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
        Err(e) => Err(
            AppError::new(
                ErrorCode::KeyringError,
                "Failed to delete secret from OS credential store",
            )
            .with_detail(e.to_string()),
        ),
    }
}

pub fn set_db_password(conn_id: &str, password: &str) -> AppResult<()> {
    set_secret(&db_key(conn_id), password)
}

pub fn get_db_password(conn_id: &str) -> AppResult<Option<String>> {
    get_secret(&db_key(conn_id))
}

pub fn delete_db_password(conn_id: &str) -> AppResult<()> {
    delete_secret(&db_key(conn_id))
}

pub fn set_ssh_secret(conn_id: &str, secret: &str) -> AppResult<()> {
    set_secret(&ssh_key(conn_id), secret)
}

pub fn get_ssh_secret(conn_id: &str) -> AppResult<Option<String>> {
    get_secret(&ssh_key(conn_id))
}

pub fn delete_ssh_secret(conn_id: &str) -> AppResult<()> {
    delete_secret(&ssh_key(conn_id))
}
