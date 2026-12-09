PATCH ?= example_patch
DOCKER_IMAGE ?= scoom-patch-tricore:latest

.PHONY: help test stp bc c elf patch docker-image clean

help:
	@echo "scoom-patch targets:"
	@echo "  make test              Run host Rust unit tests (cargo test --workspace)"
	@echo "  make stp               Build the Rust .stp patch injector CLI"
	@echo "  make bc PATCH=<name>   Compile #![no_std] Rust patch to 32-bit LE LLVM bitcode"
	@echo "  make c PATCH=<name>    Transpile Rust patch -> LLVM bitcode -> C (llvm-cbe)"
	@echo "  make elf PATCH=<name>  Compile transpiled C -> TriCore TC1791 ELF"
	@echo "  make patch PATCH=<name> Full Rust -> C -> TriCore -> .stp + patched .bin"
	@echo "  make docker-image      Build the llvm-cbe + tricore-elf-gcc Docker image"
	@echo "  make clean             Remove build/ and target/ artifacts"

test:
	cargo test --workspace

stp:
	cargo build --release -p stp

bc:
	./tools/build_patch.sh $(PATCH) --stage=bc

c:
	./tools/build_patch.sh $(PATCH) --stage=c

elf:
	./tools/build_patch.sh $(PATCH) --stage=elf

patch:
	./tools/build_patch.sh $(PATCH) --stage=stp

docker-image:
	docker build --platform linux/amd64 -f docker/Dockerfile.tricore -t $(DOCKER_IMAGE) .

clean:
	rm -rf build/ target/
