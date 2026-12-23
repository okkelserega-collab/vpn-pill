# VPN Pill

Компактный кроссплатформенный плавающий виджет («блямба») на **Rust** поверх всех окон, отображающий в реальном времени текущий внешний IPv4-адрес, страну и статус подключения VPN.

Написан на нативном GUI-фреймворке `eframe` / `egui` **без WebView и Electron** — минимальное потребление памяти, мгновенный запуск и нулевая нагрузка на CPU в простое.

---

## Возможности

- **Стиль Dark Glassmorphism:** полупрозрачная капсула (`rgba(20, 20, 25, 220)`) со скруглением `20px`, без системной рамки и заголовка, с полностью прозрачным фоном вокруг.
- **Всегда поверх всех окон:** `AlwaysOnTop` поверх полноэкранных и обычных приложений; скрыт из Dock на macOS (`LSUIElement = true`) и панели задач Windows.
- **Удобное управление:**
  - Перетаскивание мышью за любую область виджета.
  - Клик по IP-адресу копирует его в буфер обмена с коротким уведомлением `Copied!`.
  - При наведении курсора подсвечивается рамка и появляются кнопки принудительного обновления (`↻`) и закрытия (`×`).
- **Комбинированное определение VPN:**
  1. **Локальная проверка туннельных интерфейсов:**
     - **Windows:** `Wintun`, `TAP-Windows`, `WireGuard`, `Amnezia`, `Sing-box`, `Clash`, `OpenVPN`, `Outline`, `Hiddify`, `NekoRay`, `Tailscale`, `tun`/`tap`/`wg` и др. (с фильтрацией активного статуса `IfOperStatusUp` и валидного IPv4).
     - **macOS:** `tun`, `tap`, `wg`, `utun` с присвоенным IPv4-адресом. Системные `utun`-интерфейсы macOS (iCloud Private Relay, Continuity и т. д.) без активного маршрута по умолчанию (`0.0.0.0/0` или split-tunnel `0/1` + `128.0/1`) автоматически игнорируются.
  2. **Гео-проверка (для системных HTTP/SOCKS5-прокси без TUN):**
     - Если страна текущего внешнего IP отличается от `RU` (или от страны, заданной переменной окружения `VPN_HOME_COUNTRY`), статус также определяется как `VPN ON`.
- **Надёжный асинхронный мониторинг:** фоновый поток `tokio` проверяет статус каждые **5 секунд** через `https://ipinfo.io/json` с автоматическим фолбэком на `http://ip-api.com/json/` (таймаут запроса — **3 секунды**), поддержкой системных HTTP/SOCKS5 прокси и без блокировки UI.

---

## Схема интерфейса

Обычное состояние (VPN подключён):
```text
╭──────────────────────────────────────────╮
│  ●  VPN ON  |  185.24.11.90 (NL)         │
╰──────────────────────────────────────────╯
   ▲  ▲          ▲
   │  │          └── Клик копирует IP в буфер обмена
   │  └── Статус (жирный): VPN ON / VPN OFF
   └── Индикатор: #00E676 (ON), #FF5252 (OFF), #FFD740 (проверка)
```

При наведении курсора (подсветка рамки + кнопки управления):
```text
╭──────────────────────────────────────────╮
│  ●  VPN OFF |  95.165.44.12 (RU)   ↻  ×  │
╰──────────────────────────────────────────╯
                                     ▲  ▲
                Принудительное       │  └── Закрыть виджет
                обновление ──────────┘
```

После клика по IP-адресу:
```text
╭──────────────────────────────────────────╮
│  ●  VPN ON  |  Copied!             ↻  ×  │
╰──────────────────────────────────────────╯
```

---

## Поддерживаемые платформы

- **Windows 10 / 11** (`x86_64-pc-windows-msvc`)
- **macOS 12 Monterey — macOS 26 Tahoe** (Universal Binary: `aarch64-apple-darwin` Apple Silicon + `x86_64-apple-darwin` Intel)

---

## Установка из GitHub Releases

1. Перейдите в раздел **Releases** этого репозитория.
2. Скачайте файл для вашей ОС:
   - **Windows:** `vpn-pill-windows-x86_64.exe` — просто запустите (консольное окно скрыто).
   - **macOS:** `VPN-Pill-macos-universal.dmg` (или `.zip`) — перетащите `VPN Pill.app` в папку **Программы (`/Applications`)**.

### Обход Gatekeeper на macOS

Так как сборки из GitHub Actions подписаны ad-hoc подписью (без платного Apple Developer ID), macOS может показать предупреждение *«Не удаётся открыть приложение»* или *«Приложение повреждено»*. Чтобы снять карантин, выполните в терминале одну команду:

```bash
xattr -cr "/Applications/VPN Pill.app"
```

После этого `VPN Pill.app` будет запускаться штатно.

---

## Настройка базовой страны (опционально)

По умолчанию базовой страной без VPN считается `RU`. Если вы находитесь в другой стране и используете системные HTTP/SOCKS5-прокси, задайте переменную окружения `VPN_HOME_COUNTRY` (двухбуквенный ISO-код):

**Windows (PowerShell):**
```powershell
$env:VPN_HOME_COUNTRY = "KZ"
.\vpn-pill.exe
```

**macOS / Linux:**
```bash
VPN_HOME_COUNTRY=KZ open "/Applications/VPN Pill.app"
```

---

## Сборка из исходников

Требуется установленный [Rust toolchain](https://rustup.rs/) (stable, edition 2021).

### Windows 10 / 11

```powershell
cargo build --release
# Готовый файл: target\release\vpn-pill.exe
```

### macOS (Universal `.app` + `.zip` + `.dmg`)

```bash
chmod +x scripts/package_macos.sh
./scripts/package_macos.sh
# Готовые файлы появятся в папке dist/:
#   dist/VPN Pill.app
#   dist/VPN-Pill-macos-universal.zip
#   dist/VPN-Pill-macos-universal.dmg
```

---

## Автоматическая сборка релизов (GitHub Actions)

В проекте настроен workflow [`.github/workflows/release.yml`](.github/workflows/release.yml), который автоматически собирает:
- `vpn-pill-windows-x86_64.exe` на `windows-latest`
- Universal `VPN-Pill-macos-universal.zip` и `VPN-Pill-macos-universal.dmg` (`aarch64` + `x86_64` через `lipo`) на `macos-latest`
- `SHA256SUMS.txt`

и публикует их в **GitHub Releases**.

Для запуска релиза достаточно создать и отправить тег вида `v*`:

```bash
git tag v1.0.0
git push origin v1.0.0
```

Также доступна ручная сборка во вкладке **Actions → Release Build → Run workflow**.

---

## Структура проекта

```text
vpn-pill/
├── .github/
│   └── workflows/
│       └── release.yml        # CI/CD автосборка Windows + macOS Universal и публикация Release
├── macos/
│   └── Info.plist             # Конфигурация .app бандла (LSUIElement = true, macOS 12+)
├── scripts/
│   └── package_macos.sh       # Сборка Universal binary (lipo) и упаковка в .app / .zip / .dmg
├── src/
│   ├── main.rs                # Точка входа, конфигурация прозрачного окна и Tokio runtime
│   ├── network.rs             # Асинхронный запрос IP/Geo (ipinfo.io / ip-api.com) и детектор VPN
│   └── ui.rs                  # Dark Glassmorphism пилюля, векторные кнопки, drag & copy
├── .gitignore
├── Cargo.toml
└── README.md
```

## Лицензия

MIT
