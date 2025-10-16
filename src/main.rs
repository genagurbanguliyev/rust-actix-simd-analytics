use actix_web::{middleware::Logger, post, web, App, HttpResponse, HttpServer, Responder};
use anyhow::Result;
use blake3::Hasher;
use once_cell::sync::Lazy;
use rayon::prelude::*;
use rayon::ThreadPoolBuilder;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::sync::Arc;
use dotenvy::dotenv;

mod simd;

#[derive(Deserialize)]
struct AuthRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct AuthResponse {
    token: String,
}

#[derive(Deserialize)]
struct UserIdRequest {
    token: String,
}

#[derive(Serialize)]
struct UserIdResponse {
    exists: bool,
    line: Option<u64>,
}

#[derive(Deserialize)]
struct AnalyticsRequest {
    data: Vec<f32>,
}

#[derive(Serialize)]
struct AnalyticsResponse {
    len: usize,
    sum: f32,
    mean: f32,
    l2_norm: f32,
}


static TOKENS: Lazy<Arc<Vec<String>>> = Lazy::new(|| {
    let path = env::var("TOKENS_FILE").unwrap_or_else(|_| "tokens.txt".to_string());
    let content = fs::read_to_string(&path).unwrap_or_else(|_| String::new());
    let lines: Vec<String> = content
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Arc::new(lines)
});

#[post("/auth")]
async fn auth(req: web::Json<AuthRequest>) -> impl Responder {
    let salt = env::var("AUTH_SALT").unwrap_or_else(|_| "default_salt".into());
    let mut hasher = Hasher::new();
    hasher.update(req.username.as_bytes());
    hasher.update(b":");
    hasher.update(req.password.as_bytes());
    hasher.update(b":");
    hasher.update(salt.as_bytes());
    let token = hasher.finalize().to_hex().to_string();
    HttpResponse::Ok().json(AuthResponse { token })
}

#[post("/userid")]
async fn userid(req: web::Json<UserIdRequest>) -> impl Responder {
    // Parallel search for token in TOKENS
    let token = req.token.clone();
    let result = TOKENS
        .par_iter()
        .enumerate()
        .find_any(|(_i, t)| t.as_str() == token)
        .map(|(i, _)| i as u64 + 1); // 1-based line number

    HttpResponse::Ok().json(UserIdResponse {
        exists: result.is_some(),
        line: result,
    })
}

#[post("/analytics")]
async fn analytics(req: web::Json<AnalyticsRequest>) -> impl Responder {
    let data = &req.data;
    if data.is_empty() {
        return HttpResponse::Ok().json(AnalyticsResponse {
            len: 0,
            sum: 0.0,
            mean: 0.0,
            l2_norm: 0.0,
        });
    }

    // Parallel + SIMD accelerated sum and sumsq
    let (sum, sumsq) = simd::parallel_sum_and_sumsq_f32(data);
    let len = data.len();
    let mean = sum / len as f32;
    let l2_norm = sumsq.sqrt();

    HttpResponse::Ok().json(AnalyticsResponse {
        len,
        sum,
        mean,
        l2_norm,
    })
}

#[actix_web::main]
async fn main() -> Result<()> {
    // Load .env before reading any environment variables
    dotenv().ok();
    env_logger::init();

    let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".into());
    let port: u16 = env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);

    // Ensure tokens are loaded at startup (won't panic if file missing)
    let _ = Lazy::force(&TOKENS);

    // Configure Rayon global thread pool if requested
    if let Ok(rt) = env::var("RAYON_THREADS") {
        if let Ok(n) = rt.parse::<usize>() {
            let _ = ThreadPoolBuilder::new().num_threads(n).build_global();
        }
    }

    let bind_addr = format!("{}:{}", host, port);
    println!("Starting server on http://{}", bind_addr);

    let workers = env::var("WORKERS").ok().and_then(|w| w.parse::<usize>().ok()).unwrap_or_else(num_cpus::get);

    HttpServer::new(|| {
        App::new()
            .wrap(Logger::default())
            .service(auth)
            .service(userid)
            .service(analytics)
    })
    .bind(bind_addr)?
    .workers(workers)
    .run()
    .await?;

    Ok(())
}
