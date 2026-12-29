PATCH ?= example_patch
TARGET ?=
STOCK ?=
DOCKER_IMAGE ?= scoom-patch-tricore:latest
ALL_PATCHES := cbrick cop_off free_sap hsl immo_off multimap swg

BUILD_ARGS := $(if $(TARGET),--target=$(TARGET),) $(if $(STOCK),--stock=$(STOCK),)

.PHONY: help test stp bc c elf patch verify-ir verify docker-image clean

help:
	@echo "scoom-patch targets:"
	@echo "  make test              Run host Rust unit tests (cargo test --workspace)"
	@echo "  make stp               Build the Rust .stp patch injector CLI"
	@echo "  make bc PATCH=<name>   Compile #![no_std] Rust patch to 32-bit LE LLVM bitcode"
	@echo "  make c PATCH=<name>    Transpile Rust patch -> LLVM bitcode -> C (llvm-cbe)"
	@echo "  make elf PATCH=<name>  Compile transpiled C -> TriCore TC1791 ELF"
	@echo "  make patch PATCH=<name> Full Rust -> C -> TriCore -> .stp + patched .bin"
	@echo "                         (optional: TARGET=s50|a05 STOCK=firmware/stock/<file>.bin)"
	@echo "  make verify-ir         Verify LLVM IR proofs + manifests + tracked .stp v2 patches"
	@echo "  make verify            Run test, verify-ir, and full TriCore ELF/disasm proofs (S50 & A05)"
	@echo "  make docker-image      Build the llvm-cbe + tricore-elf-gcc Docker image"
	@echo "  make clean             Remove build/ and target/ artifacts"

test:
	cargo test --workspace

stp:
	cargo build --release -p stp

bc:
	./tools/build_patch.sh $(PATCH) --stage=bc $(BUILD_ARGS)

c:
	./tools/build_patch.sh $(PATCH) --stage=c $(BUILD_ARGS)

elf:
	./tools/build_patch.sh $(PATCH) --stage=elf $(BUILD_ARGS)

patch:
	./tools/build_patch.sh $(PATCH) --stage=stp $(BUILD_ARGS)

verify-ir: stp
	@set -e; \
	for NAME in $(ALL_PATCHES); do \
		for TGT in s50 a05; do \
			./tools/build_patch.sh "$${NAME}" --stage=bc --target="$${TGT}"; \
			python3 ./tools/verify_proofs.py --mode=ir --patch="$${NAME}" --target="$${TGT}"; \
		done; \
	done; \
	python3 ./tools/verify_proofs.py --mode=stp

verify: test verify-ir
	@set -e; \
	mkdir -p /tmp/scoom-verify; \
	python3 ./tools/make_synthetic_stock.py --target a05 --out /tmp/scoom-verify/synthetic_a05.bin; \
	python3 ./tools/make_synthetic_stock.py --target s50 --out /tmp/scoom-verify/synthetic_s50.bin; \
	for TGT in a05 s50; do \
		STOCK="/tmp/scoom-verify/synthetic_$${TGT}.bin"; \
		for NAME in $(ALL_PATCHES); do \
			./tools/build_patch.sh "$${NAME}" --stage=elf --target="$${TGT}" --stock="$${STOCK}"; \
			python3 ./tools/verify_proofs.py --mode=elf --patch="$${NAME}" --target="$${TGT}"; \
		done; \
	done

docker-image:
	docker build --platform linux/amd64 -f docker/Dockerfile.tricore -t $(DOCKER_IMAGE) .

clean:
	rm -rf build/ target/
