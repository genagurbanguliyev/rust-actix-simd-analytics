# Rust CPU-Accelerated Microservice (Consolidated)

High-performance Rust server using Actix-web:

- **AuthAPI**: `POST /auth` – returns an authorization token derived from username+password+salt via BLAKE3.
- **UserID**: `POST /userid` – checks whether a token exists in a text file (parallelized search with Rayon).
- **GetItemAnalytics**: `POST /analytics` – computes analytics (sum, mean, L2 norm) over an array of floats with SIMD acceleration (AVX2/AVX‑512, auto‑detected; scalar fallback) and parallelism.

Parallelism uses Rayon; SIMD uses x86 AVX2 and AVX‑512 intrinsics with safe scalar fallback (runtime auto‑detection). No GPU usage; CPU‑only.

## Requirements
- Rust 1.70+ (stable)
- x86_64 CPU (AVX‑512/AVX2 optimizations auto‑detected at runtime)

## Environment Variables

- **HOST**: bind host (default `0.0.0.0`)
- **PORT**: bind port (default `8080`)
- **TOKENS_FILE**: path to tokens file (default `tokens.txt`)
- **AUTH_SALT**: salt for token derivation (default `default_salt`)
- **WORKERS**: number of Actix workers (default: number of CPUs)
- **RAYON_THREADS**: size of Rayon global thread pool (optional, by default Rayon picks a sensible value)
- **SIMD_MODE**: `auto` | `avx512` | `avx2` | `scalar` (default `auto`)
  - `auto`: prefer AVX-512 if available, else AVX2, else scalar
  - `avx512`/`avx-512`/`avx_512`: force AVX-512 path if CPU supports `avx512f`, else falls back
  - `avx2`: force AVX2 path if supported, else falls back
  - `scalar`: disable SIMD
- **ANALYTICS_CHUNK_SIZE**: chunk size for parallel processing (default `32768`)

### There is .env.example file with environment variables. Copy it to .env and fill it with your values.

## Build and Run

Release build is recommended:

```bash
cargo build --release
./target/release/rust_service
```


## Endpoints

- **POST /auth**
  - Request:
    ```json
    { "username": "alice", "password": "secret" }
    ```
  - Response:
    ```json
    { "token": "<hex>" }
    ```

- **POST /userid**
  - Request:
    ```json
    { "token": "<hex>" }
    ```
  - Response:
    ```json
    { "exists": true, "line": 42 }
    ```
    `line` is 1-based position of the token in `TOKENS_FILE`.

- **POST /analytics**
  - Request:
    ```json
    { "data": [1.0, 2.0, 3.0] }
    ```
  - Response:
    ```json
    { "len": 3, "sum": 6.0, "mean": 2.0, "l2_norm": 3.7416575 }
    ```

## Project Layout
- `src/main.rs` – Actix-web server and handlers
- `src/simd.rs` – SIMD and parallel compute utilities
- `tokens.txt` – sample token list for testing

## Testing Quickly

1. Start the server:
   ```bash
   cargo run --release
   ```
2. Generate a token:
   ```bash
   curl -X POST http://127.0.0.1:8080/auth \
     -H 'Content-Type: application/json' \
     -d '{"username":"alice","password":"secret"}'
   ```
3. Add the token to `tokens.txt` (new line), then check `/userid`:
   ```bash
   curl -X POST http://127.0.0.1:8080/userid \
     -H 'Content-Type: application/json' \
     -d '{"token":"<paste-from-auth>"}'
   ```
4. Run analytics:
   ```bash
   curl -X POST http://127.0.0.1:8080/analytics \
     -H 'Content-Type: application/json' \
     -d '{"data":[1.0,2.0,3.0,4.0,5.0]}'
   ```

Example run:

```bash
  ./target/release/rust_service
```
