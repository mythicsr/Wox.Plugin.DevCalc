WASM := target/wasm32-wasip1/release/wox_plugin_dev_calc.wasm
# Wox's updater needs a file name that stays the same between releases.
PACKAGE := dist/wox.plugin.devcalc.wox

.PHONY: test build package clean

test:
	cargo test --release

build:
	cargo build --release --target wasm32-wasip1

package: build
	rm -rf dist
	mkdir -p dist/pkg/images
	cp plugin.json LICENSE README.md $(WASM) dist/pkg/
	cp images/app.svg images/window.png dist/pkg/images/
	cd dist/pkg && zip -q -X -r ../$(notdir $(PACKAGE)) .
	rm -rf dist/pkg

clean:
	cargo clean
	rm -rf dist
