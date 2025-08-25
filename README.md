# ProxyManager (Rust + Axum + Postgres)

Готовый сервис для управления и выдачи прокси, с рейтингом per-key и бэкграунд-воркером healthcheck.

## Быстрый старт

```bash
docker compose up --build
```

API слушает `http://localhost:8080`.

## Основные эндпоинты

- `POST /api/proxies` — добавить список прокси.
- `GET /api/proxies` — список прокси.
- `POST /api/leases` — получить прокси (лизинг) под ключ `key` и опционально тип `kind` (`http|https|socks5`).
- `POST /api/leases/{id}/heartbeat` — продлить лизинг.
- `POST /api/leases/{id}/release` — освободить лизинг.
- `POST /api/leases/{id}/feedback` — обратная связь `ok|fail` (с опциональным `cooldown_seconds`).
- `GET /healthz` — здоровье сервиса.
