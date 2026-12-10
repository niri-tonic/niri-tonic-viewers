PREFIX ?= $(HOME)/.local
CARGO ?= cargo
APP_ID = io.github.tdesaules.NiriTonicViewer

.PHONY: build check install uninstall
build:
	$(CARGO) build --release --locked

check:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --all-targets --locked -- -D warnings
	$(CARGO) test --locked
	desktop-file-validate data/$(APP_ID).desktop

install: build
	install -Dm755 target/release/niri-tonic-viewer "$(DESTDIR)$(PREFIX)/bin/niri-tonic-viewer"
	install -Dm644 data/$(APP_ID).desktop "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"
	install -Dm644 data/$(APP_ID).svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP_ID).svg"
	-update-desktop-database "$(DESTDIR)$(PREFIX)/share/applications"

uninstall:
	rm -f "$(DESTDIR)$(PREFIX)/bin/niri-tonic-viewer" "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop" "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP_ID).svg"
	-update-desktop-database "$(DESTDIR)$(PREFIX)/share/applications"
