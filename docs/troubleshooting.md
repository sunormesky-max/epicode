# Troubleshooting

## Rust build fails because of compiler version

Epicode currently requires **Rust 1.88** for the backend build and CI toolchain.

Check:

```bash
rustc --version
```

If needed:

```bash
rustup toolchain install 1.88.0
rustup override set 1.88.0
```

## Frontend can load but API calls return 404

The frontend expects the public API under `/api/*`.

Make sure your reverse proxy or ingress sends:

- `/api/*` → backend
- `/docs`, `/openapi.yaml`, `/health` → backend
- everything else → frontend

`deploy/nginx.conf` and `deploy/kubernetes/epicode.yaml` already implement this layout.

## The backend refuses to start: `admin key must be set`

The cloud binary reads `EPICODE_ADMIN_KEY` first and `TETRAMEM_ADMIN_KEY` as a fallback; it exits if neither is set, and it also exits on a known placeholder such as `replace-me` or an empty value. Generate a real secret:

```bash
export EPICODE_ADMIN_KEY="$(openssl rand -base64 32)"
```

## Recall or classification quality is degraded

Check these first:

1. `LLM_API_KEY` (or legacy `DEEPSEEK_API_KEY`) is set
2. ONNX model files are present for the backend image or local runtime
3. the backend can write to its data directory

## Search drops to keyword-only for five minutes

The backend logs `[VectorLayer] ONNX inference timeout (30s, …) — disabling ONNX for 300s` and answers with BM25 keyword search only until the cooldown expires. The tag after the timeout says which case it is:

- `queued behind the session lock` — another inference held the model for more than 30 s. Before v2.15.6 a batch embedded up to 16 texts of up to 2,000 characters in one run, which takes 30–60 s and crosses the watchdog whenever the CPU is busy or the texts are dense. Since v2.15.6 inputs are cut at 768 tokens and each batch window costs at most one full-length text (2–4 s), so this tag points at a host that is an order of magnitude slower or busier than that.
- `session lock free` — this inference itself did not return: the CPU is oversubscribed or onnxruntime is stuck. Check the load on the host; if it repeats right after a restart, move background work off the machine.

## Container starts but healthcheck fails

The cloud backend listens on **9111** by default in containerized deployments.

Verify:

```bash
curl http://localhost:9111/health
```

If you override `EPICODE_LISTEN_ADDR`, keep the healthcheck, ingress, and port mappings aligned.

## Swagger UI is missing

Swagger UI is exposed by the backend at:

- `/docs`
- `/openapi.yaml`

If those routes are unavailable through your public host, fix proxy routing first.
