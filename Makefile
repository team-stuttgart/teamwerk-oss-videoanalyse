SHELL := /bin/bash

# ffmpeg/ffprobe brauchen der Viewer (Videowiedergabe) und `hb clips` (unter Linux auch hb zum
# Lesen der Videos); unter macOS liest hb die Videos über AVFoundation. ONNX Runtime ist statisch eingebaut.
BREW_PKGS := ffmpeg

# Viewer "teamwerk-videoanalyse" (Rust, eframe/egui wie ../opencad); Abhängigkeiten offline aus Cargo.lock.
CARGO      ?= cargo
VIEWER_DIR := videoanalyse
VIEWER_BIN := teamwerk-videoanalyse
CARGO_FLAGS ?= --locked

.PHONY: help all build test test-all vet fmt viewer viewer-test viewer-run deps check-deps models m2-sam3 m2-payload m2 m2-dist app release windows

.DEFAULT_GOAL := help

help: ## diese Übersicht (Standard bei „make“ ohne Ziel)
	@echo "Aufruf: make <ziel> [VAR=wert]"
	@awk 'BEGIN {FS = ":.*## "} \
		/^##@ / { printf "\n%s\n", substr($$0, 5); next } \
		/^[a-zA-Z0-9_-]+:.*## / { printf "  \033[36m%-14s\033[0m %s\n", $$1, $$2 }' $(MAKEFILE_LIST)
	@echo ""
	@echo "Beispiele:"
	@echo "  make deps && make all                      # einrichten und alles bauen"
	@echo "  make viewer-run RUN=runs/<run> VIDEO=<pfad> PLAYER=heim:8 # Viewer, Spotlight auf #8"
	@echo "  make test-all                              # vor jedem Commit"

##@ Bauen
all: build viewer ## bin/hb und bin/teamwerk-videoanalyse bauen

build: ## hb bauen (bin/hb, Rust)
	$(CARGO) build --release $(CARGO_FLAGS) -p hb
	@mkdir -p bin && cp target/release/hb bin/hb

# Viewer bauen (Release) und nach bin/teamwerk-videoanalyse kopieren.
viewer: ## Viewer bauen (bin/teamwerk-videoanalyse, Rust)
	@command -v $(CARGO) >/dev/null || { echo "cargo nicht gefunden: Rust über https://rustup.rs installieren."; exit 1; }
	cd $(VIEWER_DIR) && $(CARGO) build --release $(CARGO_FLAGS)
	@# rm first: macOS kills a signed binary overwritten in place (cached signature)
	@mkdir -p bin && rm -f bin/$(VIEWER_BIN) && cp target/release/$(VIEWER_BIN) bin/$(VIEWER_BIN)

# Viewer: Tests, clippy ohne Warnungen, Formatierung.
viewer-test: ## Viewer: cargo fmt --check, clippy, Tests
	cd $(VIEWER_DIR) && $(CARGO) fmt --check && $(CARGO) clippy $(CARGO_FLAGS) --all-targets --no-deps -- -D warnings && $(CARGO) test $(CARGO_FLAGS)

# Viewer starten: make viewer-run RUN=runs/<run> [VIDEO=<pfad>] [AT=<sekunden>]
viewer-run: viewer ## Viewer starten: RUN=runs/<run> [VIDEO=<pfad>] [AT=<s>] [PLAYER=heim:8]
	@test -n "$(RUN)" || { echo "RUN=<run-verzeichnis> angeben"; exit 1; }
	bin/$(VIEWER_BIN) $(RUN) $(if $(VIDEO),--video "$(VIDEO)") $(if $(AT),--at $(AT)) $(if $(PLAYER),--player $(PLAYER))

# Alles prüfen: hb (clippy + Tests) und Viewer.
##@ Prüfen
test-all: vet test viewer-test ## alles prüfen: clippy, Tests, Viewer

test: ## hb-Tests (cargo test, ohne Viewer)
	$(CARGO) test $(CARGO_FLAGS) --workspace --exclude $(VIEWER_BIN)

vet: ## cargo clippy (hb)
	$(CARGO) clippy $(CARGO_FLAGS) --workspace --exclude $(VIEWER_BIN) --all-targets

fmt: ## cargo fmt (Viewer)
	@command -v $(CARGO) >/dev/null && { cd $(VIEWER_DIR) && $(CARGO) fmt; } || echo "cargo fehlt: Viewer nicht formatiert"

##@ Einrichten
# Installiert fehlende Voraussetzungen (Rust über rustup, ffmpeg über Homebrew) und lädt die
# Erkennungsmodelle.
deps: ## Voraussetzungen installieren (ffmpeg, Modelle)
	@command -v $(CARGO) >/dev/null || { echo "cargo nicht gefunden: Rust über https://rustup.rs installieren."; exit 1; }
	@if command -v brew >/dev/null; then \
		for p in $(BREW_PKGS); do \
			brew list --versions $$p >/dev/null || { echo "==> installiere $$p"; brew install $$p || exit 1; }; \
		done; \
	else echo "hinw Homebrew fehlt: ffmpeg selbst installieren (Viewer, hb clips)"; fi
	@$(MAKE) --no-print-directory models
	@$(MAKE) --no-print-directory check-deps

# Lädt die Erkennungsmodelle nach models/ (YOLOX: Apache-2.0, Megvii; CRNN: Apache-2.0,
# OpenCV Model Zoo; OSNet-Re-ID: torchreid MIT, Gewichte auf MSMT17 trainiert, nur
# nicht-kommerziell) und prüft die SHA-256-Summen.
MODELS = yolox_s.onnx yolox_m.onnx text_recognition_CRNN_EN_2021sep.onnx osnet_x0_25_msmt17.onnx ppocr_en_rec.onnx
URL_yolox_s.onnx = https://github.com/Megvii-BaseDetection/YOLOX/releases/download/0.1.1rc0/yolox_s.onnx
URL_yolox_m.onnx = https://github.com/Megvii-BaseDetection/YOLOX/releases/download/0.1.1rc0/yolox_m.onnx
URL_text_recognition_CRNN_EN_2021sep.onnx = https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/text_recognition_crnn/text_recognition_CRNN_EN_2021sep.onnx
URL_osnet_x0_25_msmt17.onnx = https://huggingface.co/kornia/osnet/resolve/main/osnet_x0_25_msmt17.onnx
# PP-OCR Texterkennung (englisch, ONNX-Export von PaddleOCR) für Rückennummern
URL_ppocr_en_rec.onnx = https://huggingface.co/monkt/paddleocr-onnx/resolve/main/languages/english/rec.onnx
SHA_ppocr_en_rec.onnx = 4e16deb22c4da6468bdca539b2cd3c8687825538b67109177c47d359ab994cd7
SHA_osnet_x0_25_msmt17.onnx = e78604f4ccda49b8f41cd0f8f7303800ce75d2361895ebb0729513c1bf53d277
SHA_yolox_s.onnx = c5c2d13e59ae883e6af3b45daea64af4833a4951c92d116ec270d9ddbe998063
SHA_yolox_m.onnx = 21ff6cfdeb53b013bac2249599e55f00bff3cfdfdab37ed7a4620818c1d15b3f
SHA_text_recognition_CRNN_EN_2021sep.onnx = a84b1f6e11a65c2d733cb0cc1f014aae3f99051e3f11447dc282faa678eee544
models: ## Erkennungsmodelle laden und prüfen
	@mkdir -p models
	@for m in $(MODELS); do \
		f=models/$$m; \
		case $$m in \
			yolox_s.onnx) url=$(URL_yolox_s.onnx); sha=$(SHA_yolox_s.onnx);; \
			yolox_m.onnx) url=$(URL_yolox_m.onnx); sha=$(SHA_yolox_m.onnx);; \
			osnet_x0_25_msmt17.onnx) url=$(URL_osnet_x0_25_msmt17.onnx); sha=$(SHA_osnet_x0_25_msmt17.onnx);; \
			ppocr_en_rec.onnx) url=$(URL_ppocr_en_rec.onnx); sha=$(SHA_ppocr_en_rec.onnx);; \
			*) url=$(URL_text_recognition_CRNN_EN_2021sep.onnx); sha=$(SHA_text_recognition_CRNN_EN_2021sep.onnx);; \
		esac; \
		if [ -f $$f ] && [ "$$(shasum -a 256 $$f | cut -d' ' -f1)" = "$$sha" ]; then echo "ok   $$f"; continue; fi; \
		echo "==> lade $$f"; curl -fL -o $$f $$url || exit 1; \
		[ "$$(shasum -a 256 $$f | cut -d' ' -f1)" = "$$sha" ] || { echo "Prüfsumme falsch: $$f"; rm -f $$f; exit 1; }; \
	done

# Prüft alle Voraussetzungen, ohne etwas zu installieren.
check-deps: ## Voraussetzungen nur prüfen
	@ok=1; \
	if command -v $(CARGO) >/dev/null; then echo "ok   cargo $$($(CARGO) --version | cut -d' ' -f2)"; \
	else echo "FEHL cargo (https://rustup.rs)"; ok=0; fi; \
	for c in ffmpeg ffprobe; do \
		if command -v $$c >/dev/null; then echo "ok   $$c"; else echo "hinw $$c fehlt: nötig für Viewer und hb clips"; fi; \
	done; \
	for m in $(MODELS); do \
		if [ -f models/$$m ]; then echo "ok   models/$$m"; else echo "FEHL models/$$m ('make models')"; ok=0; fi; \
	done; \
	[ $$ok = 1 ] || { echo "Fehlende Voraussetzungen: 'make deps' ausführen."; exit 1; }

##@ Apple Silicon
# hb für Apple Silicon als eine Datei: ONNX Runtime statisch, der SAM-3.1-Helfer (Swift + MLX)
# eingebettet. Ohne diese Einbettung (make build) läuft alles außer SAM 3.1 (ball-sam3).

# SAM-3.1-Helfer (Swift + MLX) für arm64; braucht Xcode 26 / Swift 6.2.
M2_SAM3_DD   ?= $(CURDIR)/.deps/m2-sam3-dd
M2_SAM3_OUT  := $(M2_SAM3_DD)/Build/Products/Release
# Xcode auch dann, wenn xcode-select noch auf die Command Line Tools zeigt.
XCODE_DEV    ?= $(shell if [ -d /Applications/Xcode.app ] && ! xcode-select -p 2>/dev/null | grep -q Xcode; \
	then echo /Applications/Xcode.app/Contents/Developer; else xcode-select -p 2>/dev/null; fi)
m2-sam3: ## SAM-3.1-Helfer bauen
	@DEVELOPER_DIR=$(XCODE_DEV) xcrun -f xcodebuild >/dev/null 2>&1 || { \
		echo "make m2: hb-sam3 (Swift + MLX) braucht Xcode 26, die Command Line Tools reichen nicht."; \
		echo "  Xcode aus dem App Store installieren, einmal öffnen, dann 'make m2' erneut."; exit 1; }
	@DEVELOPER_DIR=$(XCODE_DEV) xcrun -f metal >/dev/null 2>&1 || { \
		echo "make m2: der Metal-Compiler fehlt (MLX übersetzt seine GPU-Kernel damit)."; \
		echo "  'xcodebuild -downloadComponent MetalToolchain' ausführen, dann 'make m2' erneut."; exit 1; }
	cd tools/sam3 && DEVELOPER_DIR=$(XCODE_DEV) xcodebuild -scheme hb-sam3 -configuration Release -destination 'generic/platform=macOS' \
		-derivedDataPath $(M2_SAM3_DD) ARCHS=arm64 ONLY_ACTIVE_ARCH=NO \
		-skipPackagePluginValidation -skipMacroValidation -quiet build

# Eingebettete Dateien: hb-sam3 + Bundles.
M2_PAYLOAD := $(CURDIR)/.deps/m2-payload.tar.gz
m2-payload: ## eingebettete Dateien packen (baut hb-sam3 bei Bedarf)
	@test -f $(M2_SAM3_OUT)/hb-sam3 || $(MAKE) m2-sam3
	rm -rf .deps/m2-payload && mkdir -p .deps/m2-payload
	cp $(M2_SAM3_OUT)/hb-sam3 .deps/m2-payload/
	cp -R $(M2_SAM3_OUT)/mlx-swift_Cmlx.bundle $(M2_SAM3_OUT)/sam31-swift_SAM31.bundle .deps/m2-payload/
	codesign -f -s - .deps/m2-payload/hb-sam3
	COPYFILE_DISABLE=1 tar -czf $(M2_PAYLOAD) -C .deps/m2-payload .

m2: ## Apple Silicon: eine Datei mit eingebettetem hb-sam3 -> bin/hb-m2 (auch bin/hb für den Viewer)
	@# a helper older than its source would not know what hb asks of it
	@[ -n "$$(find $(M2_PAYLOAD) -newer tools/sam3/Sources/hb-sam3/main.swift -newer tools/sam3/Package.resolved 2>/dev/null)" ] || \
		{ $(MAKE) m2-sam3 && $(MAKE) m2-payload; }
	HB_PAYLOAD=$(M2_PAYLOAD) MACOSX_DEPLOYMENT_TARGET=14.0 $(CARGO) build --release $(CARGO_FLAGS) -p hb --features payload
	@mkdir -p bin && cp target/release/hb bin/hb-m2 && codesign -f -s - bin/hb-m2
	@# the viewer runs bin/hb next to it: the full version
	@rm -f bin/hb && cp bin/hb-m2 bin/hb
	@file bin/hb-m2; ls -lh bin/hb-m2; otool -L bin/hb-m2 | grep -v '/System/\|/usr/lib/' | tail -n +2 || true

# Paket für den M2: hb (arm64), Anleitung und der kalibrierte Leonberg-Run (ohne Ergebnisse,
# die der M2 neu berechnet; mit den Handbeschriftungen zum Messen).
M2_RUN := runs/leonberg-2026-09-20-h1
m2-dist: m2 ## Paket dist/hb-m2.tar.gz
	rm -rf dist/m2 && mkdir -p dist/m2/runs/leonberg-2026-09-20-h1
	cp bin/hb-m2 dist/m2/hb
	cp docs/M2.md dist/m2/
	cd $(M2_RUN) && cp -R run.json calibration.json poses.csv keyframes.json keyframes annotations.json panorama.jpg \
		match.json events.csv scoreboard.csv scoreboard.json teams.json possession_gt.csv gt_numbers.csv $(CURDIR)/dist/m2/runs/leonberg-2026-09-20-h1/
	cd dist && COPYFILE_DISABLE=1 tar -czf hb-m2.tar.gz m2 && ls -lh hb-m2.tar.gz

##@ Verteilung
# TeamWERK-VideoAnalyse.app (Viewer, hb mit SAM-Helfer, ffmpeg) als ZIP für TeamWERK (make publish-spielwerk dort).
APP_VERSION ?= $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP_ARCH ?= arm64
app: ## macOS-App -> dist/teamwerk-videoanalyse-<version>-macos-<arch>.zip [APP_ARCH=arm64|x64]
	scripts/make-app.sh $(APP_VERSION) $(APP_ARCH)

release: ## Release: make release VERSION=x.y.z (App, Tag, GitHub-Release)
	scripts/release.sh $(VERSION)

##@ Windows
# Windows x64 auf dem Apple-Silicon-Mac quer übersetzt (cargo-xwin, Rust unter .deps/rustup,
# clang-cl/lld-link aus Homebrew); Viewer, hb, ffmpeg, DirectML und VC++-Laufzeit als ZIP.
windows: ## Windows x64 -> dist/teamwerk-videoanalyse-<version>-windows-x64.zip (über cargo-xwin)
	scripts/make-windows.sh $(APP_VERSION)
