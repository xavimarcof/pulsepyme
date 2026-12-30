//! PulsePyme. Un solo programa: el servicio, que arranca en `server`, y los subcomandos que
//! ejecutan los demás procesos. docs/arquitectura.md explica el conjunto.
use axum::http::HeaderValue;
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use chrono::{NaiveDate, Utc};
use redb::ReadableDatabase;
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::{env, sync::Arc};
mod activities;
mod admin;
mod agent;
mod approvals;
mod auth;
mod avisar;
mod backup;
mod bots;
mod brand;
mod calendario;
mod cards;
mod chat;
mod contacts;
mod copias;
mod dashboard;
mod dates;
mod directory;
mod disk;
use dashboard::{control, kanban, work};
mod docs;
mod door;
mod ejemplo;
mod estreno;
mod formulario;
mod guard;
mod ia;
mod import;
mod integraciones;
mod iphone;
mod launch;
mod mail;
mod manual;
mod mcp;
mod nivel;
mod org;
mod pdf;
mod people;
mod perms;
mod push;
mod sales;
mod search;
mod server;
mod signing;
mod states;
mod store;
mod team;
mod ui;
mod vault;
mod web;
mod whatsapp;
use cards::{change, private_email_review};
use contacts::{
    Action, Contact, Deal, Profile, Quote, Task, blank,
    store::{TABLE, all, stored_contacts},
};
use sales::cents;
use states::{DealStatus, Op, Payment, QuoteStatus, Stage};
use store::{Db, err};
type Res<T> = Result<T, String>;
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    // El cifrado de todas las conexiones, las que se reciben y las que se hacen.
    let _ = tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().install_default();
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pulsepyme: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let Some(name) = args.next() else {
        return Ok(launch::start().await?);
    };
    let args: Vec<String> = args.collect();
    if let Some(done) = launch::command(&name, &args) {
        return Ok(done?);
    }
    if !args.is_empty() {
        return Err("Sobran palabras. Mira «pulsepyme ayuda»".into());
    }
    // Lo que sigue lo ejecuta el arranque, no una persona.
    match name.as_str() {
        "puerta" => return Ok(door::run().await?),
        "operario-buzones" => return Ok(launch::operator("buzones")?),
        "operario-google" => return Ok(launch::operator("google")?),
        "import-worker" => return import::worker::main(),
        "provider-worker" => {
            confine(&name)?;
            return bots::worker();
        }
        "push-worker" => {
            confine(&name)?;
            push::worker()
        }
        "hook-worker" => {
            confine(&name)?;
            avisar::worker()
        }
        "whatsapp-worker" => {
            confine(&name)?;
            whatsapp::worker()
        }
        "restore" => return Ok(backup::restore()?),
        "snapshot" => return Ok(admin::snapshot(&mut std::io::stdout())?),
        "serve" => {
            confine(&name)?;
            return server::serve().await;
        }
        _ => return Err("Esa orden no existe. Mira «pulsepyme ayuda»".into()),
    }
    Ok(())
}
/// Los procesos que lanza el arranque se encierran. A mano, sin arranque (las pruebas), no hay carpeta que
/// proteger.
fn confine(name: &str) -> Res<()> {
    match env::var_os("PULSEPYME_EN_MARCHA") {
        Some(_) => launch::confine(name),
        None => Ok(()),
    }
}
#[cfg(test)]
mod tests;
