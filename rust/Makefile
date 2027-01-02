# SPDX-License-Identifier: GPL-2.0

# Where to place rustdoc generated documentation
rustdoc_output := $(objtree)/Documentation/output/rust/rustdoc

# Clean generated host directory
clean-files := host/

obj-$(CONFIG_RUST) += core.o compiler_builtins.o ffi.o
always-$(CONFIG_RUST) += exports_core_generated.h

obj-$(CONFIG_RUST) += zerocopy.o

ifdef CONFIG_RUST_INLINE_HELPERS
always-$(CONFIG_RUST) += helpers/helpers.bc helpers/helpers_module.bc
else
obj-$(CONFIG_RUST) += helpers/helpers.o
always-$(CONFIG_RUST) += exports_helpers_generated.h
endif
# Missing prototypes are expected in the helpers since these are exported
# for Rust only, thus there is no header nor prototypes.
CFLAGS_REMOVE_helpers/helpers.o = -Wmissing-prototypes -Wmissing-declarations

always-$(CONFIG_RUST) += bindings/bindings_generated.rs bindings/bindings_helpers_generated.rs
obj-$(CONFIG_RUST) += bindings.o pin_init.o kernel.o
obj-$(CONFIG_RUST_TIMEKEEPING_READ_STATE) += timekeeping_fast_read_state.o
always-$(CONFIG_RUST) += exports_bindings_generated.h exports_kernel_generated.h

always-$(CONFIG_RUST) += uapi/uapi_generated.rs
obj-$(CONFIG_RUST) += uapi.o

ifdef CONFIG_RUST_BUILD_ASSERT_ALLOW
obj-$(CONFIG_RUST) += build_error.o
else
always-$(CONFIG_RUST) += build_error.o
endif

obj-$(CONFIG_RUST) += exports.o

always-$(CONFIG_RUST) += host/libproc_macro2.rlib host/libquote.rlib host/libsyn.rlib

always-$(CONFIG_RUST_KERNEL_DOCTESTS) += doctests_kernel_generated.rs
always-$(CONFIG_RUST_KERNEL_DOCTESTS) += doctests_kernel_generated_kunit.c

obj-$(CONFIG_RUST_KERNEL_DOCTESTS) += doctests_kernel_generated.o
obj-$(CONFIG_RUST_KERNEL_DOCTESTS) += doctests_kernel_generated_kunit.o

always-$(subst y,$(CONFIG_RUST),$(CONFIG_JUMP_LABEL)) += kernel/generated_arch_static_branch_asm.rs
ifndef CONFIG_UML
always-$(subst y,$(CONFIG_RUST),$(CONFIG_BUG)) += kernel/generated_arch_warn_asm.rs kernel/generated_arch_reachable_asm.rs
endif

# Avoids running `$(RUSTC)` when it may not be available.
ifdef CONFIG_RUST

procmacro-name = $(shell MAKEFLAGS= $(RUSTC) --print file-names --crate-name $(1) --crate-type proc-macro - </dev/null)
procmacro-extension := $(patsubst libname.%,%,$(call procmacro-name,name))

libzerocopy_derive_name := $(call procmacro-name,zerocopy_derive)
libmacros_name := $(call procmacro-name,macros)
libpin_init_internal_name := $(call procmacro-name,pin_init_internal)

always-$(CONFIG_RUST) += $(libzerocopy_derive_name) $(libmacros_name) $(libpin_init_internal_name)

# `$(rust_flags)` is passed in case the user added `--sysroot`.
rustc_sysroot := $(shell MAKEFLAGS= $(RUSTC) $(rust_flags) --print sysroot)
rustc_host_target := $(shell $(RUSTC) --version --verbose | grep -F 'host: ' | cut -d' ' -f2)
RUST_LIB_SRC ?= $(rustc_sysroot)/lib/rustlib/src/rust/library

ifneq ($(quiet),)
rust_test_quiet=-q
rustdoc_test_quiet=--test-args -q
rustdoc_test_kernel_quiet=>/dev/null
endif

cfgs-to-flags = $(patsubst %,--cfg='%',$1)

core-cfgs := \
    no_fp_fmt_parse

core-edition := $(if $(call rustc-min-version,108700),2024,2021)

core-skip_flags := \
    --edition=2021 \
    -Wunreachable_pub

core-flags := \
    --edition=$(core-edition) \
    $(call cfgs-to-flags,$(core-cfgs))

zerocopy-cfgs := \
    no_fp_fmt_parse

zerocopy-flags := \
    --cap-lints=allow \
    $(call cfgs-to-flags,$(zerocopy-cfgs))

zerocopy-envs := \
    CARGO_PKG_VERSION=0.8.54

proc_macro2-cfgs := \
    feature="proc-macro" \
    wrap_proc_macro \
    $(if $(call rustc-min-version,108800),proc_macro_span_file proc_macro_span_location)

proc_macro2-flags := \
    --cap-lints=allow \
    $(call cfgs-to-flags,$(proc_macro2-cfgs))

quote-cfgs := \
    feature="proc-macro"

quote-skip_flags := \
    --edition=2021

quote-flags := \
    --edition=2018 \
    --cap-lints=allow \
    --extern proc_macro2 \
    $(call cfgs-to-flags,$(quote-cfgs))

# `extra-traits`, `fold` and `visit` may be enabled if needed.
syn-cfgs := \
    feature="clone-impls" \
    feature="derive" \
    feature="full" \
    feature="parsing" \
    feature="printing" \
    feature="proc-macro" \
    feature="visit" \
    feature="visit-mut"

syn-flags := \
    --cap-lints=allow \
    --extern proc_macro2 \
    --extern quote \
    $(call cfgs-to-flags,$(syn-cfgs))

zerocopy_derive-cfgs := \
    zerocopy_unstable_linux

zerocopy_derive-flags := \
    --cap-lints=allow \
    --extern proc_macro2 \
    --extern quote \
    --extern syn \
    $(call cfgs-to-flags,$(zerocopy_derive-cfgs))

pin_init_internal-cfgs := \
    kernel USE_RUSTC_FEATURES

pin_init_internal-flags := \
    --extern proc_macro2 \
    --extern quote \
    --extern syn \
    $(call cfgs-to-flags,$(pin_init_internal-cfgs))

pin_init-cfgs := \
    kernel USE_RUSTC_FEATURES

pin_init-flags := \
    --extern pin_init_internal \
    --extern macros \
    $(call cfgs-to-flags,$(pin_init-cfgs))

# `rustdoc` did not save the target modifiers, thus workaround for
# the time being (https://github.com/rust-lang/rust/issues/144521).
rustdoc_modifiers_workaround := $(if $(call rustc-min-version,108800),-Cunsafe-allow-abi-mismatch=fixed-x18)

# Similarly, for doctests (https://github.com/rust-lang/rust/issues/146465).
doctests_modifiers_workaround := $(rustdoc_modifiers_workaround)$(if $(call rustc-min-version,109100),$(comma)sanitizer)

quiet_cmd_rustdoc = RUSTDOC $(if $(rustdoc_host),H, ) $<
      cmd_rustdoc = \
	$(rustc_target_envs) \
	OBJTREE=$(abspath $(objtree)) \
	$(RUSTDOC) $(filter-out $(skip_flags) --remap-path-scope=%,$(if $(rustdoc_host),$(rust_common_flags),$(rust_flags))) \
		$(rustc_target_flags) -L$(objtree)/$(obj)$(if $(rustdoc_host),/host) \
		-Zunstable-options --generate-link-to-definition \
		--output $(rustdoc_output) \
		--crate-name $(subst rustdoc-,,$@) \
		$(rustdoc_modifiers_workaround) \
		$(if $(rustdoc_host),,--sysroot=/dev/null) \
		@$(objtree)/include/generated/rustc_cfg $<

# The `html_logo_url` and `html_favicon_url` forms of the `doc` attribute
# can be used to specify a custom logo. However:
#   - The given value is used as-is, thus it cannot be relative or a local file
#     (unlike the non-custom case) since the generated docs have subfolders.
#   - It requires adding it to every crate.
#   - It requires changing `core` which comes from the sysroot.
#
# Using `-Zcrate-attr` would solve the last two points, but not the first.
# The https://github.com/rust-lang/rfcs/pull/3226 RFC suggests two new
# command-like flags to solve the issue. Meanwhile, we use the non-custom case
# and then retouch the generated files.
rustdoc: rustdoc-core rustdoc-macros rustdoc-compiler_builtins \
    rustdoc-kernel rustdoc-pin_init rustdoc-zerocopy rustdoc-zerocopy_derive
	$(Q)grep -Ehro '<a href="srctree/([^"]+)"' $(rustdoc_output) | \
		cut -d'"' -f2 | cut -d/ -f2- | while read f; do \
			if [ ! -e "$(srctree)/$$f" ]; then \
				echo "warning: srctree/ link to $$f does not exist"; \
			fi \
		done
	$(Q)cp $(srctree)/Documentation/images/logo.svg $(rustdoc_output)/static.files/
	$(Q)cp $(srctree)/Documentation/images/COPYING-logo $(rustdoc_output)/static.files/
	$(Q)find $(rustdoc_output) -name '*.html' -type f -print0 | xargs -0 sed -Ei \
		-e 's:rust-logo-[0-9a-f]+\.svg:logo.svg:g' \
		-e 's:favicon-[0-9a-f]+\.svg:logo.svg:g' \
		-e 's:<link rel="alternate icon" type="image/png" href="[/.]+/static\.files/favicon-(16x16|32x32)-[0-9a-f]+\.png">::g' \
		-e 's:<a href="srctree/([^"]+)">:<a href="$(realpath $(srctree))/\1">:g'
	$(Q)for f in $(rustdoc_output)/static.files/rustdoc-*.css; do \
		echo ".logo-container > img { object-fit: contain; }" >> $$f; done

rustdoc-proc_macro2: private rustdoc_host = yes
rustdoc-proc_macro2: private rustc_target_flags = $(proc_macro2-flags)
rustdoc-proc_macro2: $(src)/proc-macro2/lib.rs rustdoc-clean FORCE
	+$(call if_changed,rustdoc)

rustdoc-quote: private rustdoc_host = yes
rustdoc-quote: private rustc_target_flags = $(quote-flags)
rustdoc-quote: private skip_flags = $(quote-skip_flags)
rustdoc-quote: $(src)/quote/lib.rs rustdoc-clean rustdoc-proc_macro2 FORCE
	+$(call if_changed,rustdoc)

rustdoc-syn: private rustdoc_host = yes
rustdoc-syn: private rustc_target_flags = $(syn-flags)
rustdoc-syn: $(src)/syn/lib.rs rustdoc-clean rustdoc-quote FORCE
	+$(call if_changed,rustdoc)

rustdoc-zerocopy_derive: private rustdoc_host = yes
rustdoc-zerocopy_derive: private rustc_target_flags = $(zerocopy_derive-flags) \
    --extern proc_macro --crate-type proc-macro
rustdoc-zerocopy_derive: $(src)/zerocopy-derive/lib.rs rustdoc-clean rustdoc-syn FORCE
	+$(call if_changed,rustdoc)

rustdoc-macros: private rustdoc_host = yes
rustdoc-macros: private rustc_target_flags = --crate-type proc-macro \
    --extern proc_macro --extern proc_macro2 --extern quote --extern syn
rustdoc-macros: $(src)/macros/lib.rs rustdoc-clean rustdoc-proc_macro2 \
    rustdoc-quote rustdoc-syn FORCE
	+$(call if_changed,rustdoc)

rustdoc-core: private skip_flags = $(core-skip_flags)
rustdoc-core: private rustc_target_flags = $(core-flags)
rustdoc-core: $(RUST_LIB_SRC)/core/src/lib.rs rustdoc-clean FORCE
	+$(call if_changed,rustdoc)

# Even if `rustdoc` targets are not kernel objects, they should still be
# treated as such so that we pass the same flags. Otherwise, for instance,
# `rustdoc` will complain about missing sanitizer flags causing an ABI mismatch.
rustdoc-compiler_builtins: private is-kernel-object := y
rustdoc-compiler_builtins: $(src)/compiler_builtins.rs rustdoc-core FORCE
	+$(call if_changed,rustdoc)

rustdoc-zerocopy: private rustc_target_envs := $(zerocopy-envs)
rustdoc-zerocopy: private is-kernel-object := y
rustdoc-zerocopy: private rustc_target_flags = $(zerocopy-flags) \
    --extend-css $(src)/zerocopy/rustdoc/style.css
rustdoc-zerocopy: $(src)/zerocopy/src/lib.rs rustdoc-clean rustdoc-core FORCE
	+$(call if_changed,rustdoc)

rustdoc-ffi: private is-kernel-object := y
rustdoc-ffi: $(src)/ffi.rs rustdoc-core FORCE
	+$(call if_changed,rustdoc)

rustdoc-pin_init_internal: private rustdoc_host = yes
rustdoc-pin_init_internal: private rustc_target_flags = $(pin_init_internal-flags) \
    --extern proc_macro --crate-type proc-macro
rustdoc-pin_init_internal: $(src)/pin-init/internal/src/lib.rs \
    rustdoc-clean rustdoc-proc_macro2 rustdoc-quote rustdoc-syn FORCE
	+$(call if_changed,rustdoc)

rustdoc-pin_init: private rustdoc_host = yes
rustdoc-pin_init: private rustc_target_flags = $(pin_init-flags) \
    --extern pin_init_internal=$(objtree)/$(obj)/$(libpin_init_internal_name) \
    --extern alloc --cfg feature=\"alloc\"
rustdoc-pin_init: $(src)/pin-init/src/lib.rs rustdoc-pin_init_internal \
    rustdoc-macros FORCE
	+$(call if_changed,rustdoc)

rustdoc-kernel: private is-kernel-object := y
rustdoc-kernel: private rustc_target_flags = --extern ffi --extern pin_init \
    --extern build_error --extern macros \
    --extern bindings --extern uapi \
    --extern zerocopy --extern zerocopy_derive
rustdoc-kernel: $(src)/kernel/lib.rs rustdoc-core rustdoc-ffi rustdoc-macros \
    rustdoc-pin_init rustdoc-compiler_builtins $(obj)/$(libmacros_name) \
    $(obj)/bindings.o FORCE
	+$(call if_changed,rustdoc)

rustdoc-clean: FORCE
	$(Q)rm -rf $(rustdoc_output)

quiet_cmd_rustc_test_library = $(RUSTC_OR_CLIPPY_QUIET) TL $<
      cmd_rustc_test_library = \
	$(rustc_target_envs) \
	OBJTREE=$(abspath $(objtree)) \
	$(RUSTC_OR_CLIPPY) $(filter-out $(skip_flags),$(rust_common_flags) $(rustc_target_flags)) \
		@$(objtree)/include/generated/rustc_cfg \
		--crate-type $(if $(rustc_test_library_proc),proc-macro,rlib) \
		--out-dir $(objtree)/$(obj)/test --cfg testlib \
		-L$(objtree)/$(obj)/test \
		--crate-name $(subst rusttest-,,$(subst rusttestlib-,,$@)) $<

rusttestlib-zerocopy: private rustc_target_envs := $(zerocopy-envs)
rusttestlib-zerocopy: private rustc_target_flags = $(zerocopy-flags)
rusttestlib-zerocopy: $(src)/zerocopy/src/lib.rs FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-build_error: $(src)/build_error.rs FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-ffi: $(src)/ffi.rs FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-proc_macro2: private rustc_target_flags = $(proc_macro2-flags)
rusttestlib-proc_macro2: $(src)/proc-macro2/lib.rs FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-quote: private skip_flags = $(quote-skip_flags)
rusttestlib-quote: private rustc_target_flags = $(quote-flags)
rusttestlib-quote: $(src)/quote/lib.rs rusttestlib-proc_macro2 FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-syn: private rustc_target_flags = $(syn-flags)
rusttestlib-syn: $(src)/syn/lib.rs rusttestlib-quote FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-zerocopy_derive: private rustc_target_flags = $(zerocopy_derive-flags) \
    --extern proc_macro
rusttestlib-zerocopy_derive: private rustc_test_library_proc = yes
rusttestlib-zerocopy_derive: $(src)/zerocopy-derive/lib.rs rusttestlib-syn FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-macros: private rustc_target_flags = --extern proc_macro \
    --extern proc_macro2 --extern quote --extern syn
rusttestlib-macros: private rustc_test_library_proc = yes
rusttestlib-macros: $(src)/macros/lib.rs \
    rusttestlib-proc_macro2 rusttestlib-quote rusttestlib-syn FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-pin_init_internal: private rustc_target_flags = $(pin_init_internal-flags) \
    --extern proc_macro
rusttestlib-pin_init_internal: private rustc_test_library_proc = yes
rusttestlib-pin_init_internal: $(src)/pin-init/internal/src/lib.rs \
    rusttestlib-proc_macro2 rusttestlib-quote rusttestlib-syn FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-pin_init: private rustc_target_flags = $(pin_init-flags)
rusttestlib-pin_init: $(src)/pin-init/src/lib.rs rusttestlib-macros \
    rusttestlib-pin_init_internal $(obj)/$(libpin_init_internal_name) FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-kernel: private rustc_target_flags = --extern ffi \
    --extern build_error --extern macros --extern pin_init \
    --extern bindings --extern uapi \
    --extern zerocopy=$(objtree)/$(obj)/test/libzerocopy.rlib \
    --extern zerocopy_derive=$(objtree)/$(obj)/test/$(libzerocopy_derive_name)
rusttestlib-kernel: $(src)/kernel/lib.rs rusttestlib-bindings rusttestlib-uapi \
    rusttestlib-build_error rusttestlib-pin_init $(obj)/$(libmacros_name) \
    $(obj)/bindings.o rusttestlib-zerocopy rusttestlib-zerocopy_derive FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-bindings: private rustc_target_flags = --extern ffi --extern pin_init
rusttestlib-bindings: $(src)/bindings/lib.rs rusttestlib-ffi rusttestlib-pin_init FORCE
	+$(call if_changed,rustc_test_library)

rusttestlib-uapi: private rustc_target_flags = --extern ffi --extern pin_init
rusttestlib-uapi: $(src)/uapi/lib.rs rusttestlib-ffi rusttestlib-pin_init FORCE
	+$(call if_changed,rustc_test_library)

quiet_cmd_rustdoc_test = RUSTDOC T $<
      cmd_rustdoc_test = \
	$(rustc_target_envs) \
	RUST_MODFILE=test.rs \
	OBJTREE=$(abspath $(objtree)) \
	$(RUSTDOC) --test $(rust_common_flags) \
		-Zcrate-attr='feature(used_with_arg)' \
		@$(objtree)/include/generated/rustc_cfg \
		$(rustc_target_flags) $(rustdoc_test_target_flags) \
		$(rustdoc_test_quiet) \
		-L$(objtree)/$(obj)/test --output $(rustdoc_output) \
		--crate-name $(subst rusttest-,,$@) $<

quiet_cmd_rustdoc_test_kernel = RUSTDOC TK $<
      cmd_rustdoc_test_kernel = \
	rm -rf $(objtree)/$(obj)/test/doctests/kernel; \
	mkdir -p $(objtree)/$(obj)/test/doctests/kernel; \
	$(rustc_target_envs) \
	OBJTREE=$(abspath $(objtree)) \
	$(RUSTDOC) --test $(filter-out --remap-path-scope=%,$(rust_flags)) \
		-L$(objtree)/$(obj) --extern ffi --extern pin_init \
		--extern kernel --extern build_error --extern macros \
		--extern bindings --extern uapi \
		--extern zerocopy --extern zerocopy_derive \
		--no-run --crate-name kernel -Zunstable-options \
		--sysroot=/dev/null \
		$(doctests_modifiers_workaround) \
		--test-builder $(objtree)/scripts/rustdoc_test_builder \
		$< $(rustdoc_test_kernel_quiet); \
	$(objtree)/scripts/rustdoc_test_gen

%/doctests_kernel_generated.rs %/doctests_kernel_generated_kunit.c: \
    $(src)/kernel/lib.rs $(obj)/kernel.o \
    $(objtree)/scripts/rustdoc_test_builder \
    $(objtree)/scripts/rustdoc_test_gen FORCE
	+$(call if_changed,rustdoc_test_kernel)

# We cannot use `-Zpanic-abort-tests` because some tests are dynamic,
# so for the moment we skip `-Cpanic=abort`.
quiet_cmd_rustc_test = $(RUSTC_OR_CLIPPY_QUIET) T  $<
      cmd_rustc_test = \
	$(rustc_target_envs) \
	OBJTREE=$(abspath $(objtree)) \
	$(RUSTC_OR_CLIPPY) --test $(rust_common_flags) \
		@$(objtree)/include/generated/rustc_cfg \
		$(rustc_target_flags) --out-dir $(objtree)/$(obj)/test \
		-L$(objtree)/$(obj)/test \
		--crate-name $(subst rusttest-,,$@) $<; \
	$(objtree)/$(obj)/test/$(subst rusttest-,,$@) $(rust_test_quiet) \
		$(rustc_test_run_flags)

rusttest: rusttest-macros

rusttest-macros: private rustc_target_flags = --extern proc_macro \
    --extern macros --extern kernel --extern pin_init \
    --extern proc_macro2 --extern quote --extern syn
rusttest-macros: private rustdoc_test_target_flags = --crate-type proc-macro
rusttest-macros: $(src)/macros/lib.rs \
    rusttestlib-macros rusttestlib-kernel rusttestlib-pin_init FORCE
	+$(call if_changed,rustc_test)
	+$(call if_changed,rustdoc_test)

ifdef CONFIG_CC_IS_CLANG
# libclang 21 expands the object-like `current` macro as a function-like
# expression and diagnoses the macro definition as a missing-prototype
# declaration. Keep strict-prototypes enforced for C compilation, but do not
# let that bindgen-only false positive stop binding generation.
bindgen_c_flags = $(filter-out -Werror=strict-prototypes, $(c_flags)) \
	-Wno-strict-prototypes
else
# bindgen relies on libclang to parse C. Ideally, bindgen would support a GCC
# plugin backend and/or the Clang driver would be perfectly compatible with GCC.
#
# For the moment, here we are tweaking the flags on the fly. This is a hack,
# and some kernel configurations may not work (e.g. `GCC_PLUGIN_RANDSTRUCT`
# if we end up using one of those structs).
bindgen_skip_c_flags := -mno-fp-ret-in-387 -mpreferred-stack-boundary=% \
	-mskip-rax-setup -mgeneral-regs-only -msign-return-address=% \
	-mindirect-branch=thunk-extern -mindirect-branch-register \
	-mfunction-return=thunk-extern -mrecord-mcount -mabi=lp64 \
	-mindirect-branch-cs-prefix -mstack-protector-guard% -mtraceback=no \
	-mno-pointers-to-nested-functions -mno-string \
	-mno-strict-align -mstrict-align -mdirect-extern-access \
	-mexplicit-relocs -mno-check-zero-division \
	-fconserve-stack -falign-jumps=% -falign-loops=% \
	-femit-struct-debug-baseonly -fno-ipa-cp-clone -fno-ipa-sra \
	-fno-partial-inlining -fplugin-arg-arm_ssp_per_task_plugin-% \
	-fno-reorder-blocks -fno-allow-store-data-races -fasan-shadow-offset=% \
	-fzero-call-used-regs=% -fno-stack-clash-protection \
	-fno-inline-functions-called-once -fsanitize=bounds-strict \
	-fstrict-flex-arrays=% -fmin-function-alignment=% \
	-fzero-init-padding-bits=% -mno-fdpic \
	-fdiagnostics-show-context -fdiagnostics-show-context=% \
	--param=% --param asan-% -fno-isolate-erroneous-paths-dereference \
	-ffixed-r2 -mmultiple -mno-readonly-in-sdata

# Derived from `scripts/Makefile.clang`.
BINDGEN_TARGET_x86	:= x86_64-linux-gnu
BINDGEN_TARGET_arm64	:= aarch64-linux-gnu
BINDGEN_TARGET_arm	:= arm-linux-gnueabi
BINDGEN_TARGET_loongarch	:= loongarch64-linux-gnusf
BINDGEN_TARGET_s390	:= s390x-linux-gnu
# This is only for i386 UM builds, which need the 32-bit target not -m32
BINDGEN_TARGET_i386	:= i386-linux-gnu

ifdef CONFIG_PPC64
BINDGEN_TARGET_powerpc	:= powerpc64le-linux-gnu
else
BINDGEN_TARGET_powerpc	:= powerpc-linux-gnu
endif

BINDGEN_TARGET_um	:= $(BINDGEN_TARGET_$(SUBARCH))
BINDGEN_TARGET		:= $(BINDGEN_TARGET_$(SRCARCH))

# All warnings are inhibited since GCC builds are very experimental,
# many GCC warnings are not supported by Clang, they may only appear in
# some configurations, with new GCC versions, etc.
bindgen_extra_c_flags = -w --target=$(BINDGEN_TARGET)

# Auto variable zero-initialization requires an additional special option with
# clang that is going to be removed sometime in the future (likely in
# clang-18), so make sure to pass this option only if clang supports it
# (libclang major version < 16).
#
# https://github.com/llvm/llvm-project/issues/44842
# https://github.com/llvm/llvm-project/blob/llvmorg-16.0.0-rc2/clang/docs/ReleaseNotes.rst#deprecated-compiler-flags
ifdef CONFIG_INIT_STACK_ALL_ZERO
libclang_maj_ver=$(shell $(BINDGEN) $(srctree)/scripts/rust_is_available_bindgen_libclang.h 2>&1 | sed -ne 's/.*clang version \([0-9]*\).*/\1/p')
ifeq ($(shell expr $(libclang_maj_ver) \< 16), 1)
bindgen_extra_c_flags += -enable-trivial-auto-var-init-zero-knowing-it-will-be-removed-from-clang
endif
endif

bindgen_c_flags = $(filter-out $(bindgen_skip_c_flags), $(c_flags)) \
	$(bindgen_extra_c_flags)
endif

ifdef CONFIG_LTO
bindgen_c_flags_lto = $(filter-out $(CC_FLAGS_LTO), $(bindgen_c_flags))
else
bindgen_c_flags_lto = $(bindgen_c_flags)
endif

# `-fno-builtin` is passed to avoid `bindgen` from using `clang` builtin
# prototypes for functions like `memcpy` -- if this flag is not passed,
# `bindgen`-generated prototypes use `c_ulong` or `c_uint` depending on
# architecture instead of generating `usize`.
bindgen_c_flags_final = $(bindgen_c_flags_lto) -fno-builtin -D__BINDGEN__

# `--rust-target` points to our minimum supported Rust version.
quiet_cmd_bindgen = BINDGEN $@
      cmd_bindgen = \
	$(BINDGEN) $< $(bindgen_target_flags) --rust-target 1.85 \
		--use-core --with-derive-default --ctypes-prefix ffi --no-layout-tests \
		--no-debug '.*' --enable-function-attribute-detection \
		-o $@ -- $(bindgen_c_flags_final) -DMODULE \
		$(bindgen_target_cflags) $(bindgen_target_extra)

$(obj)/bindings/bindings_generated.rs: private bindgen_target_flags = \
    $(shell grep -Ev '^#|^$$' $(src)/bindgen_parameters)
$(obj)/bindings/bindings_generated.rs: private bindgen_target_extra = ; \
    sed -Ei 's/pub const RUST_CONST_HELPER_([a-zA-Z0-9_]*)/pub const \1/g' $@
$(obj)/bindings/bindings_generated.rs: $(src)/bindings/bindings_helper.h \
    $(src)/bindgen_parameters FORCE
	$(call if_changed_dep,bindgen)

$(obj)/uapi/uapi_generated.rs: private bindgen_target_flags = \
    $(shell grep -Ev '^#|^$$' $(src)/bindgen_parameters)
$(obj)/uapi/uapi_generated.rs: $(src)/uapi/uapi_helper.h \
    $(src)/bindgen_parameters FORCE
	$(call if_changed_dep,bindgen)

# See `CFLAGS_REMOVE_helpers.o` above. In addition, Clang on C does not warn
# with `-Wmissing-declarations` (unlike GCC), so it is not strictly needed here
# given it is `libclang`; but for consistency, future Clang changes and/or
# a potential future GCC backend for `bindgen`, we disable it too.
$(obj)/bindings/bindings_helpers_generated.rs: private bindgen_target_flags = \
    --blocklist-type '.*' --allowlist-var '' \
    --allowlist-function 'rust_helper_.*'
$(obj)/bindings/bindings_helpers_generated.rs: private bindgen_target_cflags = \
    -I$(objtree)/$(obj) -Wno-missing-prototypes -Wno-missing-declarations
$(obj)/bindings/bindings_helpers_generated.rs: private bindgen_target_extra = ; \
    sed -Ei 's/pub fn rust_helper_([a-zA-Z0-9_]*)/#[link_name="rust_helper_\1"]\n    pub fn \1/g' $@
$(obj)/bindings/bindings_helpers_generated.rs: $(src)/helpers/helpers.c FORCE
	$(call if_changed_dep,bindgen)

quiet_cmd_rust_helper = HELPER  $@
      cmd_rust_helper = \
	$(CC) $(filter-out $(CFLAGS_REMOVE_helpers/helpers.o), $(c_flags)) \
		-c -g0 $< -emit-llvm -o $@

$(obj)/helpers/helpers.bc: private part-of-builtin := y
$(obj)/helpers/helpers_module.bc: private part-of-module := y
$(obj)/helpers/helpers.bc $(obj)/helpers/helpers_module.bc: $(src)/helpers/helpers.c FORCE
	+$(call if_changed_dep,rust_helper)

# Rust-defined public symbols that retain a non-GPL export class. C emits
# their EXPORT_SYMBOL() metadata, so the automatic Rust exporter must skip
# them to avoid duplicate GPL exports.
rust_non_gpl_exports := \
	__put_user_ns \
	task_cpu \
	task_is_runnable \
	set_tsk_need_resched \
	clear_tsk_need_resched \
	test_tsk_need_resched \
	set_need_resched_current \
	owner_on_cpu \
	sched_proxy_exec \
	avg_vruntime \
	update_zero_vruntime \
	entity_eligible \
	update_entity_lag \
	rt_prio \
	rt_or_dl_prio \
	rt_task \
	rt_or_dl_task \
	rt_or_dl_task_policy \
	dl_prio \
	dl_task \
	dl_time_before \
	cpupri_init \
	cpupri_cleanup \
	mm_flags_test \
	mm_flags_test_and_set \
	mm_flags_test_and_clear \
	mm_flags_set \
	mm_flags_clear \
	mm_flags_clear_all \
	vma_init \
	vm_flags_init \
	vm_flags_reset \
	vma_flags_reset_once \
	vm_flags_set \
	vm_flags_clear \
	__vm_flags_mod \
	vm_flags_mod \
	irq_work_is_pending \
	irq_work_is_busy \
	irq_work_is_hard \
	irqd_is_enabled_on_suspend \
	irqd_is_wakeup_set \
	irqd_irq_disabled \
	irqd_irq_masked \
	irqd_irq_inprogress \
	irqd_is_wakeup_armed \
	irqd_is_forwarded_to_vcpu \
	irqd_can_reserve \
	tasklet_trylock \
	tasklet_schedule \
	tasklet_hi_schedule \
	tasklet_disable_nosync \
	tasklet_disable_in_atomic \
	tasklet_disable \
	tasklet_enable \
	__mutex_init \
	__kmalloc_cache_noprof \
	__kmalloc_cache_node_noprof \
	__kmalloc_noprof \
	__kmalloc_node_noprof \
	__kmem_cache_create_args \
	kfree \
	kfree_sensitive \
	kmem_cache_alloc_lru_noprof \
	kmem_cache_alloc_node_noprof \
	kmem_cache_alloc_noprof \
	kmem_cache_destroy \
	kmem_cache_free \
	kmem_cache_free_bulk \
	kmem_cache_shrink \
	vfree \
	vmap \
	vunmap \
	__move_to_shrink_list \
	d_make_discardable \
	dput \
	deactivate_locked_super \
	deactivate_super \
	ihold \
	iput \
	iput_not_last \
	new_inode \
	sget_fc \
	sync_filesystem \
	iterate_supers_type \
	shrink_dentry_list \
	alloc_file_pseudo \
	dentry_create \
	finish_no_open \
	finish_open \
	fput \
	__fput_sync \
	close_fd \
	posix_test_lock \
	posix_lock_file \
	locks_delete_block \
	fd_install \
	fdget \
	fget \
	fget_raw \
	fget_task_next \
	get_unused_fd_flags \
	put_unused_fd \
	sock_alloc_file \
	sock_alloc \
	sock_release \
	sock_create_lite \
	__sock_create \
	sock_create \
	sock_create_kern \
	sk_alloc \
	sk_free \
	__alloc_skb \
	__kfree_skb \
	sk_skb_reason_drop \
	kfree_skb_list_reason \
	consume_skb \
	napi_consume_skb \
	skb_clone \
	__pskb_copy_fclone \
	pskb_expand_head \
	__skb_unclone_keeptruesize \
	skb_copy_expand \
	skb_split \
	skb_shift \
	__skb_recv_udp \
	__folio_put \
	folios_put_refs \
	release_pages \
	__folio_batch_release \
	alloc_pages_node_noprof \
	__folio_alloc_noprof \
	__free_pages \
	free_pages \
	page_frag_cache_drain \
	__page_frag_cache_drain \
	__page_frag_alloc_align \
	page_frag_free \
	page_pool_create_percpu \
	page_pool_create \
	page_pool_alloc_netmems \
	page_pool_alloc_pages \
	page_pool_put_unrefed_netmem \
	page_pool_put_unrefed_page \
	page_pool_put_netmem_bulk \
	page_pool_alloc_frag_netmem \
	page_pool_alloc_frag \
	page_pool_enable_direct_recycling \
	page_pool_disable_direct_recycling \
	page_pool_destroy \
	page_pool_update_nid \
	bio_uninit \
	bio_init \
	bio_reset \
	bio_chain \
	bio_alloc_bioset \
	bio_kmalloc \
	bio_put \
	bio_alloc_clone \
	bio_init_clone \
	submit_bio_wait \
	bio_endio \
	bio_split \
	submit_bio_noacct \
	submit_bio \
	alloc_netdev_mqs \
	free_netdev \
	register_netdevice \
	register_netdev \
	unregister_netdevice_queue \
	unregister_netdevice_many \
	unregister_netdev \
	__napi_schedule \
	napi_schedule_prep \
	__napi_schedule_irqoff \
	napi_complete_done \
	netif_napi_add_weight_locked \
	napi_disable_locked \
	napi_disable \
	napi_enable_locked \
	napi_enable \
	__netif_napi_del_locked \
	__netif_rx \
	netif_rx \
	netif_receive_skb_core \
	netif_receive_skb \
	netif_receive_skb_list \
	dev_pick_tx_zero \
	sk_tx_queue_get \
	netdev_pick_tx \
	__dev_queue_xmit \
	__dev_direct_xmit \
	qdisc_create_dflt \
	qdisc_reset \
	dst_init \
	dst_alloc \
	dst_dev_put \
	dst_release \
	dst_release_immediate \
	neigh_lookup \
	neigh_destroy \
	__neigh_event_send \
	neigh_resolve_output \
	__filemap_get_folio_mpol \
	rw_verify_area \
	vfs_llseek \
	__put_cred \
	__task_pid_nr_ns \
	__xa_alloc \
	__xa_alloc_cyclic \
	abort_creds \
	commit_creds \
	cred_fscmp \
	get_task_cred \
	idr_alloc_cyclic \
	idr_get_next \
	prepare_creds \
	prepare_kernel_cred \
	set_create_files_as \
	set_security_override \
	__refcount_add_not_zero \
	__refcount_add_not_zero_limited_acquire \
	__refcount_add \
	__refcount_sub_and_test \
	__refcount_dec \
	refcount_warn_saturate \
	refcount_dec_if_one \
	refcount_dec_not_one \
	refcount_dec_and_mutex_lock \
	refcount_dec_and_lock \
	refcount_dec_and_lock_irqsave \
	vm_munmap \
	kref_init \
	kref_read \
	kref_get \
	kref_put \
	kref_put_mutex \
	kref_put_lock \
	kref_get_unless_zero \
	rcuwait_init \
	rcuwait_active \
	prepare_to_rcuwait \
	finish_rcuwait \
	rcuwait_wake_up \
	closure_sub \
	closure_put \
	__closure_wake_up \
	closure_wait \
	__closure_sync \
	closure_return_sync \
	__closure_sync_timeout \
	closure_debug_create \
	closure_debug_destroy \
	closure_nr_remaining \
	closure_set_stopped \
	closure_get \
	closure_get_not_zero \
	closure_init \
	closure_init_stack \
	closure_init_stack_release \
	init_task_work \
	task_work_pending \
	exit_task_work \
	__init_swait_queue_head \
	swake_up_locked \
	swake_up_one \
	swake_up_all \
	prepare_to_swait_exclusive \
	prepare_to_swait_event \
	finish_swait \
	add_wait_queue \
	add_wait_queue_exclusive \
	remove_wait_queue \
	__wake_up \
	prepare_to_wait \
	prepare_to_wait_exclusive \
	init_wait_entry \
	prepare_to_wait_event \
	do_wait_intr \
	do_wait_intr_irq \
	finish_wait \
	autoremove_wake_function \
	wait_woken \
	woken_wake_function \
	woken_wake_bit_function \
	wake_up_process \
	default_wake_function \
	bit_waitqueue \
	wake_bit_function \
	__wait_on_bit \
	out_of_line_wait_on_bit \
	__wait_on_bit_lock \
	out_of_line_wait_on_bit_lock \
	__wake_up_bit \
	wake_up_bit \
	__var_waitqueue \
	init_wait_var_entry \
	wake_up_var \
	bit_wait \
	bit_wait_io \
	sema_init \
	down \
	down_interruptible \
	down_killable \
	down_trylock \
	down_timeout \
	up \
	__init_rwsem \
	down_read \
	down_read_interruptible \
	down_read_killable \
	down_read_trylock \
	down_write \
	down_write_killable \
	down_write_trylock \
	up_read \
	up_write \
	downgrade_write \
	down_read_nested \
	down_read_killable_nested \
	_down_write_nest_lock \
	down_read_non_owner \
	down_write_nested \
	down_write_killable_nested \
	up_read_non_owner \
	rwsem_is_locked \
	rwsem_assert_held_nolockdep \
	rwsem_assert_held_write_nolockdep \
	rwsem_assert_held \
	rwsem_assert_held_write \
	rwsem_is_contended \
	mutex_init_generic \
	mutex_init_lockdep \
	mutex_is_locked \
	mutex_lock \
	mutex_lock_interruptible \
	mutex_lock_killable \
	mutex_trylock \
	mutex_unlock \
	_mutex_trylock_nest_lock \
	ww_mutex_init \
	ww_mutex_destroy \
	ww_mutex_is_locked \
	ww_mutex_trylock \
	ww_mutex_unlock \
	rust_qrwlock_read_lock \
	rust_qrwlock_write_lock \
	queued_read_trylock \
	queued_write_trylock \
	queued_read_unlock \
	queued_write_unlock \
	queued_read_lock_slowpath \
	queued_write_lock_slowpath \
	queued_spin_lock_slowpath \
	kobject_init \
	kobject_get \
	kobject_get_unless_zero \
	kobject_put \
	kobject_del \
	kset_register \
	kset_unregister \
	lockref_init \
	lockref_is_dead \
	lockref_is_dead_or_zero \
	lockref_get \
	lockref_get_not_zero \
	lockref_put_return \
	lockref_put_or_lock \
	lockref_mark_dead \
	lockref_get_not_dead \
	rb_insert_color \
	rb_erase \
	__rb_insert_augmented \
	__rb_erase_color \
	rb_next \
	rb_prev \
	rb_replace_node \
	rb_replace_node_rcu \
	rb_next_postorder \
	rb_first_postorder \
	list_sort \
	__genradix_ptr \
	__genradix_ptr_alloc \
	__genradix_iter_peek \
	__genradix_iter_peek_prev \
	__genradix_prealloc \
	__genradix_free \
	atomic_dec_and_lock \
	_atomic_dec_and_lock_irqsave \
	atomic_dec_and_raw_lock \
	_atomic_dec_and_raw_lock_irqsave \
	atomic_dec_and_mutex_lock \
	init_completion \
	reinit_completion \
	complete_acquire \
	complete_release \
	timer_pending \
	hrtimer_set_expires \
	hrtimer_set_expires_range \
	hrtimer_set_expires_range_ns \
	hrtimer_add_expires \
	hrtimer_add_expires_ns \
	hrtimer_get_expires \
	hrtimer_get_softexpires \
	hrtimer_expires_remaining \
	hrtimer_is_queued \
	complete \
	complete_all \
	wait_for_completion \
	wait_for_completion_timeout \
	wait_for_completion_io \
	wait_for_completion_io_timeout \
	wait_for_completion_interruptible \
	wait_for_completion_interruptible_timeout \
	wait_for_completion_killable \
	wait_for_completion_state \
	wait_for_completion_killable_timeout \
	try_wait_for_completion \
	completion_done \
	init_waitqueue_entry \
	waitqueue_active \
	wq_has_single_sleeper \
	wq_has_sleeper \
	__add_wait_queue \
	__add_wait_queue_entry_tail \
	swait_active \
	swq_has_sleeper \
	recalc_sigpending \
	__kfifo_in \
	__kfifo_out_peek \
	__kfifo_out_linear \
	__kfifo_out \
	__kfifo_from_user \
	__kfifo_to_user \
	__kfifo_dma_in_prepare \
	__kfifo_dma_out_prepare \
	__kfifo_max_r \
	__kfifo_len_r \
	__kfifo_in_r \
	__kfifo_out_peek_r \
	__kfifo_out_linear_r \
	__kfifo_out_r \
	__kfifo_skip_r \
	__kfifo_from_user_r \
	__kfifo_to_user_r \
	__kfifo_dma_in_prepare_r \
	__kfifo_dma_in_finish_r \
	__kfifo_dma_out_prepare_r \
	_find_first_bit \
	_find_first_and_bit \
	_find_first_andnot_bit \
	_find_first_and_and_bit \
	_find_first_zero_bit \
	_find_next_bit \
	_find_next_and_bit \
	_find_next_andnot_bit \
	_find_next_or_bit \
	_find_next_zero_bit \
	__find_nth_bit \
	__find_nth_and_bit \
	__find_nth_and_andnot_bit \
	_find_last_bit \
	find_next_clump8 \
	find_random_bit \
	__bitmap_equal \
	__bitmap_or_equal \
	__bitmap_complement \
	__bitmap_shift_right \
	__bitmap_shift_left \
	bitmap_cut \
	__bitmap_and \
	__bitmap_or \
	__bitmap_weighted_or \
	__bitmap_weighted_xor \
	__bitmap_xor \
	__bitmap_andnot \
	__bitmap_replace \
	__bitmap_intersects \
	__bitmap_subset \
	__bitmap_weight \
	__bitmap_weight_and \
	__bitmap_weight_andnot \
	__bitmap_set \
	__bitmap_clear \
	bitmap_find_next_zero_area_off \
	bitmap_remap \
	bitmap_bitremap \
	__bitmap_scatter \
	__bitmap_gather \
	bitmap_from_arr32 \
	bitmap_to_arr32 \
	bitmap_from_arr64 \
	bitmap_to_arr64 \
	mtree_load

# Rust-defined production symbols that must not receive automatic exports.
rust_unexported_symbols := \
	__x64_sys_brk \
	__ia32_sys_brk \
	rust_brk_entry_state_test_reset \
	rust_brk_entry_state_test_fail_next \
	rust_brk_entry_state_test_failures \
	rust_brk_entry_state_test_count \
	do_mmap \
	rust_mmap_entry_state_test_reset \
	rust_mmap_entry_state_test_fail_next \
	rust_mmap_entry_state_test_failures \
	rust_mmap_entry_state_test_count \
	mmap_region \
	rust_vma_region_state_test_reset \
	rust_vma_region_state_test_fail_next \
	rust_vma_region_state_test_failures \
	rust_vma_region_state_test_count \
	copy_vma \
	vma_expand \
	vma_shrink \
	split_vma \
	__split_vma \
	vma_modify \
	commit_merge \
	copy_vma_and_data \
	move_page_tables \
	move_pgt_entry \
	move_vma \
	mremap_to \
	mremap_at \
	remap_move \
	do_mremap \
	rust_mremap_entry_state_test_reset \
	rust_mremap_entry_state_test_fail_next \
	rust_mremap_entry_state_test_failures \
	rust_mremap_entry_state_test_count \
	rust_vma_modify_state_test_reset \
	rust_vma_modify_state_test_fail_next \
	rust_vma_modify_state_test_failures \
	rust_vma_modify_state_test_count \
	mprotect_fixup \
	do_mprotect_pkey \
	rust_mprotect_entry_state_test_reset \
	rust_mprotect_entry_state_test_fail_next \
	rust_mprotect_entry_state_test_failures \
	rust_mprotect_entry_state_test_count \
	__mmput \
	rust_mm_teardown_state_test_reset \
	rust_mm_teardown_state_test_fail_next \
	rust_mm_teardown_state_test_failures \
	rust_mm_teardown_state_test_count \
	mas_next \
	mas_next_range \
	mas_prev \
	mas_prev_range \
	mas_find \
	mas_find_range \
	mas_find_rev \
	mas_find_range_rev \
	mas_preallocate \
	mas_store \
	mas_store_gfp \
	mas_store_prealloc \
	mas_erase \
	mas_destroy \
	rust_maple_tree_entry_state_test_reset \
	rust_maple_tree_entry_state_test_fail_next \
	rust_maple_tree_entry_state_test_failures \
	rust_maple_tree_entry_state_test_count \
	xa_load \
	xas_load \
	xas_destroy \
	xas_nomem \
	xas_create_range \
	xas_store \
	xas_get_mark \
	xas_set_mark \
	xas_clear_mark \
	xas_init_marks \
	xas_split_alloc \
	xas_split \
	xas_try_split_min_order \
	xas_try_split \
	xas_pause \
	__xas_prev \
	__xas_next \
	xas_find \
	xas_find_marked \
	xas_find_conflict \
	xa_store_range \
	xas_get_order \
	xa_get_order \
	xa_destroy \
	rust_xarray_entry_state_test_reset \
	rust_xarray_entry_state_test_fail_next \
	rust_xarray_entry_state_test_failures \
	rust_xarray_entry_state_test_count \
	walk_page_range_mm_unsafe \
	walk_page_range \
	walk_kernel_page_table_range \
	walk_kernel_page_table_range_lockless \
	walk_page_range_debug \
	walk_page_range_vma_unsafe \
	walk_page_range_vma \
	walk_page_vma \
	walk_page_mapping \
	rust_page_table_walk_state_test_reset \
	rust_page_table_walk_state_test_fail_next \
	rust_page_table_walk_state_test_failures \
	rust_page_table_walk_state_test_count \
	map_kernel_pages_prepare \
	map_kernel_pages_complete \
	vm_insert_page \
	vm_insert_pages \
	vm_map_pages \
	vm_map_pages_zero \
	vmf_insert_pfn_prot \
	vmf_insert_pfn \
	vmf_insert_page_mkwrite \
	vmf_insert_mixed \
	vmf_insert_mixed_mkwrite \
	remap_pfn_range_prepare \
	remap_pfn_range_complete \
	remap_pfn_range \
	rust_page_table_map_state_test_reset \
	rust_page_table_map_state_test_fail_next \
	rust_page_table_map_state_test_fail_remap_after \
	rust_page_table_map_state_test_failures \
	rust_page_table_map_state_test_count \
	unpin_user_page \
	unpin_user_pages_dirty_lock \
	unpin_user_page_range_dirty_lock \
	unpin_user_pages \
	unpin_user_folio \
	get_user_pages_remote \
	get_user_pages \
	get_user_pages_unlocked \
	get_user_pages_fast_only \
	get_user_pages_fast \
	pin_user_pages_fast \
	pin_user_pages_remote \
	pin_user_pages \
	pin_user_pages_unlocked \
	rust_gup_pin_state_test_reset \
	rust_gup_pin_state_test_fail_next \
	rust_gup_pin_state_test_fail_after \
	rust_gup_pin_state_test_failures \
	rust_gup_pin_state_test_count \
	allow_direct_reclaim \
	throttle_direct_reclaim \
	shrink_node \
	shrink_zones \
	do_try_to_free_pages \
	flush_reclaim_state \
	snapshot_refaults \
	try_to_free_pages \
	rust_direct_reclaim_state_test_reset \
	rust_direct_reclaim_state_test_fail_next \
	rust_direct_reclaim_state_test_fail_stage \
	rust_direct_reclaim_state_test_failures \
	rust_direct_reclaim_state_test_count \
	rust_direct_reclaim_state_test_run \
	rust_direct_reclaim_state_test_policy \
	rust_direct_reclaim_state_test_last_gfp_mask \
	rust_direct_reclaim_state_test_task_state_clear \
	wakeup_kswapd \
	kswapd_clear_hopeless \
	kswapd_try_clear_hopeless \
	kswapd_test_hopeless \
	kswapd_run \
	kswapd_stop \
	rust_kswapd_state_test_reset \
	rust_kswapd_state_test_fail_next \
	rust_kswapd_state_test_fail_stage \
	rust_kswapd_state_test_failures \
	rust_kswapd_state_test_count \
	rust_kswapd_state_test_run \
	rust_kswapd_state_test_policy \
	rust_kswapd_state_test_task_state_clear \
	try_to_compact_pages \
	reset_isolation_suitable \
	compaction_suitable \
	compaction_defer_reset \
	compaction_zonelist_suitable \
	wakeup_kcompactd \
	kcompactd_run \
	kcompactd_stop \
	rust_compaction_compact_node \
	rust_compaction_state_test_reset \
	rust_compaction_state_test_fail_next \
	rust_compaction_state_test_fail_stage \
	rust_compaction_state_test_failures \
	rust_compaction_state_test_count \
	rust_compaction_state_test_run \
	rust_compaction_state_test_policy \
	rust_compaction_state_test_task_state_clear \
	mlock_drain_local \
	mlock_drain_remote \
	need_mlock_drain \
	mlock_folio \
	mlock_new_folio \
	munlock_folio \
	user_shm_lock \
	user_shm_unlock \
	rust_mlock_state_test_reset \
	rust_mlock_state_test_schedule_bypass \
	rust_mlock_state_test_fail_next \
	rust_mlock_state_test_fail_stage \
	rust_mlock_state_test_failures \
	rust_mlock_state_test_count \
	rust_mlock_state_test_run \
	rust_mlock_state_test_policy \
	rust_mlock_state_test_state_clear \
	__get_vma_policy \
	get_vma_policy \
	mpol_rebind_task \
	mpol_rebind_mm \
	apply_policy_zone \
	mempolicy_in_oom_domain \
	init_nodemask_of_mempolicy \
	rust_mempolicy_rebind_policy \
	rust_mempolicy_state_test_reset \
	rust_mempolicy_state_test_schedule_bypass \
	rust_mempolicy_state_test_fail_next \
	rust_mempolicy_state_test_fail_stage \
	rust_mempolicy_state_test_failures \
	rust_mempolicy_state_test_count \
	rust_mempolicy_state_test_run \
	rust_mempolicy_state_test_policy \
	rust_mempolicy_state_test_state_clear \
	find_lock_task_mm \
	oom_badness \
	exit_oom_victim \
	oom_killer_enable \
	oom_killer_disable \
	out_of_memory \
	pagefault_out_of_memory \
	__x64_sys_process_mrelease \
	__ia32_sys_process_mrelease \
	rust_oom_reaper \
	rust_oom_wake_reaper \
	rust_oom_evaluate_task \
	rust_oom_kill_memcg_member \
	rust_oom_kill_state_test_reset \
	rust_oom_kill_state_test_schedule_bypass \
	rust_oom_kill_state_test_fail_next \
	rust_oom_kill_state_test_fail_stage \
	rust_oom_kill_state_test_failures \
	rust_oom_kill_state_test_count \
	rust_oom_kill_state_test_run \
	rust_oom_kill_state_test_policy \
	rust_oom_kill_state_test_state_clear \
	do_xdp_generic \
	generic_xdp_tx \
	rust_xdp_action_test_plan \
	rust_xdp_action_test_drop \
	tracepoint_probe_register_prio_may_exist \
	tracepoint_probe_register_prio \
	tracepoint_probe_register \
	tracepoint_probe_unregister \
	for_each_kernel_tracepoint \
	rust_tracepoint_test_fail_next \
	rust_tracepoint_test_reset \
	rust_tracepoint_test_failure_count \
	perf_event_disable \
	perf_event_enable \
	perf_event_refresh \
	perf_event_pause \
	perf_event_read_value \
	perf_event_addr_filters_sync \
	rust_perf_event_state_set_state \
	rust_perf_event_state_event_sched_in \
	rust_perf_event_state_event_sched_out \
	rust_perf_event_state_group_sched_in \
	rust_perf_event_state_group_sched_out \
	rust_perf_event_state_disable_event \
	rust_perf_event_state_disable_local \
	rust_perf_event_state_disable_cpu \
	rust_perf_event_state_enable_local \
	rust_perf_event_state_enable_cpu \
	rust_perf_event_state_refresh_local \
	rust_perf_event_state_read_value_locked \
	rust_perf_event_state_test_reset \
	rust_perf_event_state_test_count \
	__perf_event_init_context \
	alloc_perf_context \
	get_ctx \
	put_ctx \
	perf_event_ctx_lock_nested \
	perf_event_ctx_lock \
	perf_event_ctx_unlock \
	unclone_ctx \
	perf_lock_task_context \
	perf_pin_task_context \
	perf_unpin_context \
	__perf_init_event_pmu_context \
	find_get_pmu_context \
	get_pmu_ctx \
	put_pmu_ctx \
	find_get_context \
	inherit_task_group \
	perf_event_init_context \
	perf_event_init_task \
	perf_event_exit_task_context \
	perf_event_exit_task \
	perf_event_free_task \
	perf_event_delayed_put \
	rust_perf_context_free_ctx_rcu \
	rust_perf_context_free_epc_rcu \
	rust_perf_context_free_cpc_rcu \
	rust_perf_context_state_test_reset \
	rust_perf_context_state_test_count \
	rust_perf_context_state_test_failure_count \
	rust_perf_context_state_test_fail_next \
	rust_netlink_message_test_reset \
	rust_netlink_message_test_count \
	rust_netlink_message_test_failure_count \
	rust_netlink_message_test_fail_next \
	rust_netlink_message_test_stage \
	io_req_ref_inc_not_zero \
	io_req_ref_put_and_test_atomic \
	io_req_ref_put_and_test \
	io_req_ref_get \
	io_req_ref_put \
	__io_req_set_refcount \
	io_req_set_refcount \
	rust_io_uring_request_test_reset \
	rust_io_uring_request_test_count \
	rust_io_uring_request_test_stage \
	io_submit_sqes \
	io_get_sqe \
	io_init_req \
	io_check_restriction \
	io_submit_sqe \
	io_submit_fail_init \
	io_req_sqe_copy \
	io_queue_sqe \
	io_queue_async \
	io_queue_sqe_fallback \
	io_submit_state_start \
	io_submit_state_end \
	io_commit_sqring \
	rust_io_uring_submission_state_test_reset \
	rust_io_uring_submission_state_test_count \
	rust_io_uring_submission_state_test_failure_count \
	rust_io_uring_submission_state_test_fail_next \
	rust_io_uring_submission_state_test_simulate_failure \
	new_userfaultfd \
	userfaultfd_ctx_get \
	userfaultfd_ctx_put \
	userfaultfd_features \
	userfaultfd_is_initialized \
	userfaultfd_wp_async_ctx \
	userfaultfd_rwp_async_ctx \
	userfaultfd_api \
	userfaultfd_release \
	userfaultfd_poll \
	userfaultfd_ioctl \
	rust_userfaultfd_test_reset \
	rust_userfaultfd_test_count \
	rust_userfaultfd_test_failure_count \
	rust_userfaultfd_test_fail_next \
	rust_userfaultfd_test_stage \
	zswap_pool_create \
	zswap_pool_destroy \
	__zswap_pool_empty \
	__zswap_pool_release \
	zswap_pool_tryget \
	zswap_pool_get \
	zswap_pool_put \
	zswap_pool_current \
	zswap_pool_current_get \
	zswap_pool_find_get \
	rust_zswap_pool_test_reset \
	rust_zswap_pool_test_count \
	rust_zswap_pool_test_failure_count \
	rust_zswap_pool_test_fail_next \
	rust_zswap_pool_test_stage \
	__reset_page_owner \
	__set_page_owner \
	__folio_set_owner_migrate_reason \
	__split_page_owner \
	__folio_copy_owner \
	rust_page_owner_test_reset \
	rust_page_owner_test_stop \
	rust_page_owner_test_count \
	rust_page_owner_test_failure_count \
	rust_page_owner_test_fail_next \
	rust_page_owner_test_stage \
	rust_page_owner_test_observe_concurrent \
	__memblock_reserve \
	memblock_free \
	memblock_phys_free \
	memblock_reserved_mark_noinit \
	memblock_reserved_mark_kern \
	rust_memblock_test_reserve \
	rust_memblock_test_remove \
	rust_memblock_test_mark \
	rust_memblock_test_should_remove \
	rust_memblock_test_should_release \
	rust_memblock_test_reset \
	rust_memblock_test_count \
	rust_memblock_test_failure_count \
	rust_memblock_test_fail_next \
	rust_memblock_test_stage \
	rust_memblock_test_observe_concurrent \
	dma_map_phys \
	dma_unmap_phys \
	dma_map_page_attrs \
	dma_unmap_page_attrs \
	__dma_map_sg_attrs \
	dma_map_sg_attrs \
	dma_map_sgtable \
	dma_unmap_sg_attrs \
	dma_map_resource \
	dma_unmap_resource \
	__dma_sync_single_for_cpu \
	__dma_sync_single_for_device \
	__dma_sync_sg_for_cpu \
	__dma_sync_sg_for_device \
	__dma_need_sync \
	dma_need_unmap \
	dma_setup_need_sync \
	dma_get_sgtable_attrs \
	dma_can_mmap \
	dma_mmap_attrs \
	rust_dma_mapping_test_reset \
	rust_dma_mapping_test_count \
	rust_dma_mapping_test_fail_next \
	rust_dma_mapping_test_failure_count \
	rust_dma_mapping_test_route \
	rust_dma_mapping_test_require_coherent_allowed \
	rust_dma_mapping_test_observe_concurrent \
	driver_deferred_probe_add \
	driver_deferred_probe_del \
	driver_deferred_probe_trigger \
	driver_deferred_probe_retrigger \
	device_block_probing \
	device_unblock_probing \
	device_set_deferred_probe_reason \
	driver_deferred_probe_check_state \
	deferred_probe_extend_timeout \
	deferred_probe_work_func \
	deferred_probe_timeout_work_func \
	deferred_probe_initcall \
	rust_deferred_probe_test_reset \
	rust_deferred_probe_test_count \
	rust_deferred_probe_test_failure_count \
	rust_deferred_probe_test_fail_next \
	rust_deferred_probe_test_stage \
	rust_deferred_probe_test_check_state \
	rust_deferred_probe_test_should_trigger \
	rust_deferred_probe_test_should_retrigger \
	rust_deferred_probe_test_should_schedule_timeout \
	rust_deferred_probe_test_should_extend_timeout \
	rust_deferred_probe_test_observe_concurrent \
	sysfs_add_file_mode_ns \
	sysfs_add_bin_file_mode_ns \
	rust_sysfs_kf_seq_show \
	rust_sysfs_kf_read \
	rust_sysfs_kf_write \
	rust_sysfs_kf_bin_read \
	rust_sysfs_kf_bin_write \
	rust_sysfs_attribute_test_reset \
	rust_sysfs_attribute_test_count \
	rust_sysfs_attribute_test_fail_next \
	rust_sysfs_attribute_test_failure_count \
	rust_sysfs_attribute_test_observe_concurrent \
	__pm_runtime_idle \
	__pm_runtime_resume \
	__pm_runtime_suspend \
	__pm_runtime_disable \
	__pm_runtime_set_status \
	__pm_runtime_use_autosuspend \
	pm_runtime_allow \
	pm_runtime_barrier \
	pm_runtime_block_if_disabled \
	pm_runtime_enable \
	pm_runtime_forbid \
	pm_runtime_get_if_active \
	pm_runtime_get_if_in_use \
	pm_runtime_irq_safe \
	pm_runtime_no_callbacks \
	pm_runtime_set_autosuspend_delay \
	pm_runtime_unblock \
	pm_schedule_suspend \
	rust_pm_runtime_idle_locked \
	rust_pm_runtime_resume_locked \
	rust_pm_runtime_suspend_locked \
	rust_pm_runtime_test_reset \
	rust_pm_runtime_test_count \
	rust_pm_runtime_test_observe_concurrent \
	device_link_add \
	device_link_del \
	device_link_remove \
	device_link_flag_is_sync_state_only \
	rust_device_link_sync_state_deferred \
	device_links_check_suppliers \
	device_links_supplier_sync_state_pause \
	device_links_supplier_sync_state_resume \
	device_links_force_bind \
	device_links_driver_bound \
	device_links_no_driver \
	device_links_driver_cleanup \
	device_links_busy \
	device_links_unbind_consumers \
	device_links_purge \
	rust_device_link_test_reset \
	rust_device_link_test_count \
	rust_device_link_test_initial_state \
	rust_device_link_test_classify \
	rust_device_link_test_managed_flags \
	rust_device_link_test_observe_concurrent \
	bprm_execve \
	do_execveat_common \
	exec_binprm \
	kernel_execve \
	rust_execve_loader_state_test_count \
	rust_execve_loader_state_test_fail_next \
	rust_execve_loader_state_test_failure_count \
	rust_execve_loader_state_test_reset \
	rust_execve_loader_state_test_simulate_failure \
	__do_wait \
	kernel_wait \
	kernel_wait4 \
	kernel_waitid \
	kernel_waitid_prepare \
	pid_child_should_wake \
	rust_wait_child_state_test_count \
	rust_wait_child_state_test_fail_next \
	rust_wait_child_state_test_failure_count \
	rust_wait_child_state_test_reset \
	rust_wait_child_state_test_simulate_failure \
	do_notify_pidfd \
	pidfd_create \
	pidfd_get_pid \
	pidfd_get_task \
	pidfd_open \
	pidfd_pid \
	pidfd_poll \
	pidfd_prepare \
	pidfd_send_signal \
	rust_pidfd_operation_state_test_count \
	rust_pidfd_operation_state_test_fail_next \
	rust_pidfd_operation_state_test_failure_count \
	rust_pidfd_operation_state_test_reset \
	rust_pidfd_operation_state_test_simulate_failure \
	process_vm_rw \
	process_vm_rw_core \
	process_vm_rw_pages \
	process_vm_rw_single_vec \
	rust_process_vm_access_test_count \
	rust_process_vm_access_test_fail_next \
	rust_process_vm_access_test_failure_count \
	rust_process_vm_access_test_reset \
	rust_process_vm_access_test_simulate_failure \
	rseq_register \
	rseq_reregister \
	rseq_length_valid \
	rseq_transition_operation \
	rseq_unregister \
	rust_rseq_transition_test_count \
	rust_rseq_transition_test_fail_next \
	rust_rseq_transition_test_failure_count \
	rust_rseq_transition_test_reset \
	rust_rseq_transition_test_simulate_failure \
	create_user_ns \
	unshare_userns \
	user_namespace_release \
	userns_get \
	userns_install \
	userns_owner \
	userns_put \
	ns_get_owner \
	rust_user_namespace_test_count \
	rust_user_namespace_test_fail_next \
	rust_user_namespace_test_failure_count \
	rust_user_namespace_test_reset \
	rust_user_namespace_test_simulate_failure \
	ksys_setns \
	check_setns_flags \
	prepare_nsset \
	validate_nsset \
	commit_nsset \
	put_nsset \
	ksys_unshare \
	rust_unshare_setns_test_count \
	rust_unshare_setns_test_fail_next \
	rust_unshare_setns_test_failure_count \
	rust_unshare_setns_test_reset \
	rust_unshare_setns_test_simulate_failure \
	cap_bprm_creds_from_file \
	cap_capset \
	cap_task_fix_setuid \
	cap_task_prctl \
	rust_capability_test_count \
	rust_capability_test_fail_next \
	rust_capability_test_failure_count \
	rust_capability_test_reset \
	rust_capability_test_simulate_failure \
	keyctl_keyring_clear \
	keyctl_keyring_link \
	keyctl_keyring_move \
	keyctl_keyring_unlink \
	rust_keyring_test_count \
	rust_keyring_test_fail_next \
	rust_keyring_test_failure_count \
	rust_keyring_test_reset \
	rust_keyring_test_simulate_failure \
	__seccomp_permit_syscall \
	do_seccomp \
	prctl_get_seccomp \
	prctl_set_seccomp \
	rust_seccomp_filter_state_test_classify \
	rust_seccomp_filter_state_test_count \
	rust_seccomp_filter_state_test_fail_next \
	rust_seccomp_filter_state_test_failure_count \
	rust_seccomp_filter_state_test_filter_data \
	rust_seccomp_filter_state_test_reset \
	rust_seccomp_filter_state_test_simulate_failure \
	__audit_syscall_entry \
	__audit_syscall_exit \
	rust_audit_syscall_state_test_count \
	rust_audit_syscall_state_test_fail_next \
	rust_audit_syscall_state_test_failure_count \
	rust_audit_syscall_state_test_reset \
	rust_audit_syscall_state_test_simulate_failure \
	audit_rule_change \
	audit_del_rule \
	audit_dupe_rule \
	audit_free_rule_rcu \
	audit_update_lsm_rules \
	rust_audit_rule_state_test_count \
	rust_audit_rule_state_test_fail_next \
	rust_audit_rule_state_test_failure_count \
	rust_audit_rule_state_test_reset \
	rust_audit_rule_state_test_simulate_failure \
	netlink_lookup \
	netlink_insert \
	netlink_getsockbyportid \
	netlink_autobind \
	netlink_remove \
	rust_netlink_port_state_test_count \
	rust_netlink_port_state_test_fail_next \
	rust_netlink_port_state_test_failure_count \
	rust_netlink_port_state_test_reset \
	rust_netlink_port_state_test_simulate_failure \
	rust_iov_iter_state_test_count \
	rust_iov_iter_state_test_fail_next \
	rust_iov_iter_state_test_failure_count \
	rust_iov_iter_state_test_reset \
	rust_iov_iter_state_test_simulate_failure \
	rust_bio_vector_test_reset \
	rust_bio_vector_test_count \
	rust_bio_vector_test_failure_count \
	rust_bio_vector_test_fail_next \
	rust_bio_vector_test_simulate_failure \
	rust_bio_split_test_reset \
	rust_bio_split_test_count \
	rust_bio_split_test_failure_count \
	rust_bio_split_test_fail_next \
	rust_bio_split_test_simulate_failure \
	rust_bio_integrity_test_reset \
	rust_bio_integrity_test_count \
	rust_bio_integrity_test_failure_count \
	rust_bio_integrity_test_fail_next \
	rust_bio_integrity_test_simulate_failure \
	iov_iter_init \
	iov_iter_kvec \
	iov_iter_bvec \
	iov_iter_folio_queue \
	iov_iter_xarray \
	iov_iter_discard \
	import_ubuf \
	iov_iter_advance \
	iov_iter_revert \
	iov_iter_single_seg_count \
	iov_iter_restore \
	rust_address_space_test_count \
	rust_address_space_test_fail_next \
	rust_address_space_test_failure_count \
	rust_address_space_test_reset \
	rust_address_space_test_simulate_failure \
	address_space_init_once \
	unmap_mapping_pages \
	unmap_mapping_range \
	truncate_inode_pages \
	truncate_inode_pages_final \
	invalidate_inode_pages2 \
	truncate_pagecache \
	truncate_setsize \
	truncate_pagecache_range \
	rust_splice_pipe_test_count \
	rust_splice_pipe_test_fail_next \
	rust_splice_pipe_test_failure_count \
	rust_splice_pipe_test_reset \
	rust_splice_pipe_test_simulate_failure \
	splice_to_pipe \
	add_to_pipe \
	copy_splice_read \
	__splice_from_pipe \
	iter_file_splice_write \
	vfs_splice_read \
	splice_direct_to_actor \
	do_splice_direct \
	splice_file_range \
	splice_file_to_pipe \
	do_splice \
	do_tee \
	rust_fsnotify_event_test_count \
	rust_fsnotify_event_test_fail_next \
	rust_fsnotify_event_test_failure_count \
	rust_fsnotify_event_test_reset \
	rust_fsnotify_event_test_simulate_failure \
	fsnotify_get_cookie \
	fsnotify_destroy_event \
	fsnotify_insert_event \
	fsnotify_remove_queued_event \
	fsnotify_peek_first_event \
	fsnotify_remove_first_event \
	fsnotify_flush_notify \
	rust_dcache_shrink_test_count \
	rust_dcache_shrink_test_fail_next \
	rust_dcache_shrink_test_failure_count \
	rust_dcache_shrink_test_reset \
	rust_file_lock_state_test_count \
	rust_file_lock_state_test_fail_next \
	rust_file_lock_state_test_failure_count \
	rust_file_lock_state_test_reset \
	rust_helper_file_lock_posix_lock_inode \
	shrink_dcache_sb \
	shrink_dcache_parent \
	shrink_dcache_for_umount \
	d_invalidate \
	kernel_clone \
	clone3_args_valid \
	rust_kernel_clone_state_test_reset \
	rust_kernel_clone_state_test_count \
	rust_kernel_clone_state_test_failure_count \
	rust_kernel_clone_state_test_valid_count \
	rust_kernel_clone_state_test_invalid_count \
	rust_kernel_clone_state_test_fail_next \
	rust_kernel_clone_state_test_simulate_failure \
	sem_last_holder \
	slab_is_available \
	d_inode \
	d_inode_rcu \
	d_is_negative \
	d_is_positive \
	inode_lock \
	inode_unlock \
	inode_trylock \
	inode_is_locked \
	sigaddset \
	sigdelset \
	sigismember \
	sigisemptyset \
	sigemptyset \
	sigfillset \
	init_sigpending \
	valid_signal \
	files_lookup_fd_raw \
	files_lookup_fd_locked \
	close_on_exec \
	fd_empty \
	BORROWED_FD \
	CLONED_FD \
	fdput \
	fdput_pos \
	rust_helper_fd_file_rcu_raw_table \
	rust_helper_fd_file_rcu_checked_table \
	rust_helper_fd_file_rcu_max_fds \
	rust_helper_fd_file_rcu_nospec_mask \
	rust_helper_fd_file_rcu_entry_raw \
	rust_helper_fd_file_rcu_test_bit \
	rust_helper_fd_file_rcu_assert_locked \
	rust_helper_fd_file_rcu_fput \
	rust_helper_fd_file_rcu_unlock_pos \
	rust_fd_file_rcu_record_event \
	bio_flagged \
	bio_set_flag \
	bio_clear_flag \
	bio_has_data \
	bio_get \
	bio_list_add \
	bio_list_add_head \
	bio_list_pop \
	blk_queue_start_drain \
	blk_queue_enter \
	blk_queue_exit \
	rust_block_request_queue_state_test_reset \
	rust_block_request_queue_state_test_fail_next \
	rust_block_request_queue_state_test_failure_count \
	rust_ipv6_transport_state_test_reset \
	rust_ipv6_transport_state_test_fail_next \
	rust_ipv6_transport_state_test_failure_count \
	rust_netfilter_hook_state_test_reset \
	rust_netfilter_hook_state_test_fail_next \
	rust_netfilter_hook_state_test_failure_count \
	inet6_add_protocol \
	inet6_del_protocol \
	inet6_add_offload \
	inet6_del_offload \
	rust_helper_bio_request_state_smp_mb_before_atomic \
	rust_helper_bio_request_state_count_inc \
	rust_helper_bio_event \
	clear_notify_signal \
	__set_notify_signal \
	set_notify_signal \
	task_sigpending \
	signal_pending \
	__fatal_signal_pending \
	fatal_signal_pending \
	signal_pending_state \
	rust_helper_signal_task_freezer_clear_notify \
	rust_helper_signal_task_freezer_after_atomic \
	rust_helper_signal_task_freezer_test_and_set_notify \
	rust_helper_signal_task_freezer_wake_interruptible \
	rust_helper_signal_task_freezer_kick \
	rust_helper_signal_task_freezer_test_sigpending \
	rust_helper_signal_task_freezer_test_notify_signal \
	rust_helper_signal_task_freezer_read_flags \
	sk_peek_offset \
	sk_peek_offset_bwd \
	sk_peek_offset_fwd \
	sock_owned_by_me \
	sock_not_owned_by_me \
	sock_owned_by_user \
	sock_owned_by_user_nocheck \
	sock_release_ownership \
	rust_helper_socket_transport_peek_read \
	rust_helper_socket_transport_peek_write \
	rust_helper_socket_transport_owned_read \
	rust_helper_socket_transport_owned_write \
	rust_helper_socket_transport_owned_by_me \
	rust_helper_socket_transport_not_owned_by_me \
	rust_helper_socket_transport_check_release \
	rust_helper_socket_transport_release \
	rust_helper_socket_transport_test_failure \
	rust_socket_transport_test_active \
	rust_socket_transport_test_record_event \
	rust_socket_transport_test_failure \
	rust_socket_transport_test_fail_next \
	rust_socket_transport_test_reset \
	rust_socket_transport_test_failure_count \
	rust_socket_transport_test_event_count \
	rust_socket_transport_test_event \
	tcp_ecn_mode_any \
	tcp_ecn_mode_rfc3168 \
	tcp_ecn_mode_accecn \
	tcp_ecn_disabled \
	tcp_ecn_mode_pending \
	tcp_bound_to_half_wnd \
	tcp_rto_max \
	tcp_rto_min \
	rust_helper_tcp_option_congestion_ecn_flags \
	rust_helper_tcp_option_congestion_max_window \
	rust_helper_tcp_option_congestion_header_len \
	rust_helper_tcp_option_congestion_rto_max \
	rust_helper_tcp_option_congestion_rto_min \
	rust_helper_tcp_option_congestion_dst_rto_min \
	rust_helper_tcp_option_congestion_test_failure \
	rust_tcp_option_congestion_test_record_event \
	rust_tcp_option_congestion_test_fail_next \
	rust_tcp_option_congestion_test_reset \
	rust_tcp_option_congestion_test_failure_count \
	rust_tcp_option_congestion_test_event_count \
	rust_tcp_option_congestion_test_event \
	rt_is_input_route \
	rt_is_output_route \
	neigh_key_eq32 \
	neigh_key_eq128 \
	neigh_confirm \
	neigh_release \
	neigh_clone \
	neigh_event_send \
	rust_helper_route_neighbour_state_is_input \
	rust_helper_route_neigh_key_word \
	rust_helper_route_neighbour_state_jiffies \
	rust_helper_route_neighbour_state_confirmed_read \
	rust_helper_route_neighbour_state_confirmed_write \
	rust_helper_route_neighbour_state_ref_inc \
	rust_helper_route_neighbour_state_ref_dec_and_test \
	rust_helper_route_neighbour_state_destroy \
	rust_helper_route_neighbour_state_used_read \
	rust_helper_route_neighbour_state_used_write \
	rust_helper_route_neighbour_state_read \
	rust_helper_route_neighbour_state_event_core \
	rust_helper_route_neighbour_state_test_failure \
	rust_route_neighbour_state_test_record_event \
	rust_route_neighbour_state_test_fail_next \
	rust_route_neighbour_state_test_reset \
	rust_route_neighbour_state_test_failure_count \
	rust_route_neighbour_state_test_event_count \
	rust_route_neighbour_state_test_event \
	devm_mutex_release \
	rust_mutex_test_fail_devm_add \
	rust_mutex_test_should_fail_devm_add \
	refcount_set \
	refcount_set_release \
	refcount_read \
	percpu_ref_get \
	percpu_ref_get_many \
	percpu_ref_put \
	percpu_ref_put_many \
	percpu_ref_tryget \
	percpu_ref_tryget_many \
	percpu_ref_tryget_live \
	percpu_ref_tryget_live_rcu \
	pick_task_fair \
	sched_balance_domains \
	sched_balance_newidle \
	select_fallback_rq \
	migration_cpu_stop \
	get_avenrun \
	calc_load_fold_active \
	calc_global_load \
	calc_global_load_tick \
	sched_update_numa \
	sched_domains_numa_masks_set \
	sched_domains_numa_masks_clear \
	sched_numa_find_closest \
	sched_domains_free_llc_id \
	__mod_timer \
	__timer_delete \
	__try_to_del_timer_sync \
	__timer_delete_sync \
	__run_timer_base \
	timers_prepare_cpu \
	timers_dead_cpu \
	clear_itimer \
	it_real_fn \
	__folio_mark_dirty \
	__folio_end_writeback \
	rust_folio_mark_dirty_core \
	rust_folio_mark_dirty_lock_core \
	rust_folio_redirty_for_writepage_core \
	rust_folio_cancel_dirty_core \
	rust_folio_clear_dirty_for_io_core \
	rust_folio_start_writeback_core \
	rust_folio_writeback_test_branch_mask \
	rust_force_page_cache_ra_core \
	rust_page_cache_sync_ra_core \
	rust_page_cache_async_ra_core \
	rust_wb_queue_io_core \
	get_vm_area \
	get_vm_area_caller \
	__get_vm_area_caller \
	find_vm_area \
	remove_vm_area \
	vm_area_map_pages \
	vm_area_unmap_pages \
	__zone_watermark_ok \
	zone_watermark_ok \
	zone_watermark_fast \
	__rmqueue_smallest \
	find_suitable_fallback \
	get_pfnblock_migratetype \
	get_pfnblock_bit \
	set_pfnblock_bit \
	clear_pfnblock_bit \
	set_pageblock_migratetype \
	init_pageblock_migratetype \
	devres_node_add \
	devres_node_remove \
	rust_devres_resource_state_test_reset \
	rust_devres_resource_state_test_fail_next \
	rust_devres_resource_state_test_failure_count \
	vfree_atomic \
	__fput \
	__get_unused_fd_flags \
	__consume_stateless_skb \
	__alloc_pages_noprof \
	free_pages_nolock \
	free_pcppages_bulk \
	free_frozen_page_commit \
	__rmqueue_pcplist \
	rmqueue_bulk \
	rmqueue_pcplist \
	decay_pcp_high \
	drain_pages_zone \
	drain_zone_pages \
	find_vmap_lowest_match \
	is_within_this_va \
	classify_va_fit_type \
	__alloc_vmap_area \
	find_vmap_area \
	find_unlink_vmap_area \
	free_vmap_area \
	free_vmap_area_noflush \
	barn_get_empty_sheaf \
	barn_get_full_or_empty_sheaf \
	barn_replace_empty_sheaf \
	barn_replace_full_sheaf \
	refill_sheaf \
	__prefill_sheaf_pfmemalloc \
	kmem_cache_prefill_sheaf \
	kmem_cache_refill_sheaf \
	kmem_cache_return_sheaf \
	kmem_cache_alloc_from_sheaf_noprof \
	kmem_cache_sheaf_size \
	__kmem_cache_do_shrink \
	__kmem_cache_shrink \
	__kmem_cache_shutdown \
	__kmem_cache_release \
	__kmem_cache_empty \
	obj_cgroup_charge \
	obj_cgroup_uncharge \
	lruvec_page_state \
	lruvec_page_state_monotonic \
	lruvec_page_state_local \
	mod_memcg_lruvec_state \
	reparent_memcg_lruvec_state_local \
	mem_cgroup_update_lru_size \
	rust_memcg_lru_reparent_v2 \
	reparent_memcg1_lruvec_state_local \
	lru_gen_reparent_memcg \
	lru_gen_release_memcg \
	swap_usage_add \
	swap_usage_sub \
	swap_range_alloc \
	swap_range_free \
	relocate_cluster \
	__swap_cluster_alloc_entries \
	alloc_swap_scan_cluster \
	__swap_cluster_put_entry \
	__swap_cluster_free_entries \
	swap_put_entries_cluster \
	cma_get_base \
	cma_get_size \
	cma_new_area \
	cma_drop_area \
	cma_init_reserved_mem \
	cma_validate_zones \
	cma_activate_area \
	cma_reserve_pages_on_error \
	cma_reserve_early \
	cma_intersects \
	cma_alloc_frozen \
	cma_alloc_frozen_compound \
	cma_release_frozen \
	rust_cma_area_state_test_reset \
	rust_cma_area_state_test_fail_next \
	rust_cma_area_state_test_fail_always \
	rust_cma_area_state_test_count \
	rust_cma_area_state_test_failure_count \
	rust_cma_area_state_test_set_zone_override \
	rust_cma_area_state_test_set_release_dry_run \
	rust_memcg_obj_consume_stock_locked \
	rust_memcg_obj_refill_stock_locked \
	rust_memcg_obj_account_stock \
	rust_memcg_obj_drain_stock \
	rust_memcg_obj_stock_flush_required \
	rust_memcg_obj_charge_rounded \
	online_mem_sections \
	offline_mem_sections \
	adjust_present_page_count \
	section_taint_zone_device \
	start_isolate_page_range \
	undo_isolate_page_range \
	test_pages_isolated \
	rust_pcp_page_test_reset \
	rust_pcp_page_test_count \
	page_pool_inflight \
	page_pool_set_pp_info \
	page_pool_clear_pp_info \
	rust_page_pool_release_retry \
	page_pool_use_xdp_mem \
	rust_page_pool_test_fail_next \
	rust_page_pool_test_failure_count \
	rust_page_pool_test_reset \
	bio_free \
	bio_chain_and_submit \
	bio_submit_or_kill \
	bio_chain_endio \
	rust_bio_wait_endio \
	rust_bio_endio_cb \
	bio_iov_iter_set \
	bio_iov_iter_get_pages \
	bio_set_pages_dirty \
	bio_check_pages_dirty \
	bio_split_discard \
	bio_split_rw \
	bio_split_zone_append \
	bio_split_write_zeroes \
	__bio_split_to_limits \
	bio_integrity_alloc_buf \
	bio_integrity_free_buf \
	bio_integrity_setup_default \
	bio_integrity_free \
	bio_integrity_init \
	bio_integrity_map_user \
	bio_integrity_map_iter \
	bio_integrity_unmap_user \
	bio_integrity_advance \
	bio_integrity_clone \
	__bio_integrity_endio \
	blk_flush_integrity \
	fs_bio_integrity_alloc \
	fs_bio_integrity_free \
	fs_bio_integrity_verify \
	blk_rq_merge_ok \
	blk_try_merge \
	elv_merge \
	blk_attempt_plug_merge \
	__blk_mq_tag_busy \
	blk_mq_tag_wakeup_all \
	__blk_mq_tag_idle \
	blk_mq_get_tags \
	blk_mq_get_tag \
	blk_mq_put_tag \
	blk_mq_put_tags \
	blk_mq_tag_resize_shared_tags \
	blk_mq_tag_update_sched_shared_tags \
	__blk_mq_alloc_driver_tag \
	rust_blk_mq_tag_state_test_reset \
	rust_blk_mq_tag_state_test_count \
	rust_blk_mq_tag_state_test_failure_count \
	rust_blk_mq_tag_state_test_fail_next \
	rust_blk_mq_tag_state_test_wait_mode \
	rust_blk_mq_tag_state_test_wait_count \
	blk_mq_alloc_request \
	blk_mq_alloc_request_hctx \
	blk_mq_free_request \
	blk_mq_complete_request_remote \
	blk_mq_complete_request \
	blk_mq_start_request \
	__blk_mq_end_request \
	blk_mq_end_request \
	rust_blk_mq_request_alloc \
	rust_blk_mq_request_late_init \
	rust_blk_mq_request_finish \
	rust_blk_mq_request_free_final \
	rust_blk_mq_request_end_acct \
	rust_blk_mq_request_state_test_reset \
	rust_blk_mq_request_state_test_capture \
	rust_blk_mq_request_state_test_count \
	rust_blk_mq_request_state_test_failure_count \
	rust_blk_mq_request_state_test_fail_next \
	rust_blk_mq_request_state_test_trace_count \
	rust_blk_mq_request_state_test_trace_at \
	blk_mq_sched_mark_restart_hctx \
	__blk_mq_sched_restart \
	blk_mq_sched_dispatch_requests \
	blk_mq_sched_bio_merge \
	blk_mq_sched_try_insert_merge \
	blk_mq_sched_reg_debugfs \
	blk_mq_sched_unreg_debugfs \
	blk_mq_free_sched_tags \
	blk_mq_free_sched_res \
	blk_mq_free_sched_res_batch \
	blk_mq_free_sched_ctx_batch \
	blk_mq_alloc_sched_ctx_batch \
	blk_mq_alloc_sched_tags \
	blk_mq_alloc_sched_res \
	blk_mq_alloc_sched_res_batch \
	blk_mq_init_sched \
	blk_mq_sched_free_rqs \
	blk_mq_exit_sched \
	rust_blk_mq_scheduler_state_test_reset \
	rust_blk_mq_scheduler_state_test_capture \
	rust_blk_mq_scheduler_state_test_count \
	rust_blk_mq_scheduler_state_test_failure_count \
	rust_blk_mq_scheduler_state_test_fail_next \
	rust_blk_mq_scheduler_state_test_trace_count \
	rust_blk_mq_scheduler_state_test_trace_at \
	elevator_alloc \
	elv_update_nr_hw_queues \
	elevator_set_default \
	elevator_set_none \
	elv_iosched_store \
	elv_iosched_show \
	rust_elevator_release \
	rust_elevator_attr_show \
	rust_elevator_attr_store \
	rust_elevator_switch_state_test_reset \
	rust_elevator_switch_state_test_capture \
	rust_elevator_switch_state_test_count \
	rust_elevator_switch_state_test_failure_count \
	rust_elevator_switch_state_test_fail_next \
	rust_elevator_switch_state_test_set_result \
	rust_elevator_switch_state_test_trace_count \
	rust_elevator_switch_state_test_trace_at \
	rust_elevator_switch_state_test_change \
	rust_elevator_switch_state_test_switch \
	rust_elevator_switch_state_test_change_done \
	rust_elevator_switch_state_test_register_queue \
	rust_elevator_switch_state_test_unregister_queue \
	__blk_mq_requeue_request \
	blk_mq_requeue_request \
	blk_mq_requeue_work \
	blk_mq_kick_requeue_list \
	blk_mq_delay_kick_requeue_list \
	blk_mq_rq_timed_out \
	blk_mq_req_expired \
	blk_mq_check_expired \
	blk_mq_handle_expired \
	blk_mq_timeout_work \
	blk_abort_request \
	blk_rq_timeout \
	blk_add_timer \
	rust_request_timeout_state_test_reset \
	rust_request_timeout_state_test_count \
	rust_request_timeout_state_test_failure_count \
	rust_request_timeout_state_test_fail_next \
	rust_request_timeout_state_test_capture \
	rust_request_timeout_state_test_trace_count \
	rust_request_timeout_state_test_trace_at \
	throtl_pd_alloc \
	throtl_pd_init \
	throtl_pd_online \
	throtl_pd_offline \
	throtl_pd_free \
	tg_release \
	tg_update_carryover \
	tg_conf_updated \
	blk_throtl_init \
	throtl_pending_timer_fn \
	blk_throtl_dispatch_work_fn \
	blk_throtl_cancel_bios \
	__blk_throtl_bio \
	blk_throtl_exit \
	rust_block_throttle_state_test_reset \
	rust_block_throttle_state_test_count \
	rust_block_throttle_state_test_failure_count \
	rust_block_throttle_state_test_fail_next \
	rust_block_throttle_state_test_capture \
	rust_block_throttle_state_test_trace_count \
	rust_block_throttle_state_test_trace_at \
	__alloc_disk_node \
	add_disk_final \
	__add_disk \
	blk_report_disk_dead \
	__blk_mark_disk_dead \
	__del_gendisk \
	disable_elv_switch \
	disk_release \
	rust_gendisk_lifecycle_test_reset \
	rust_gendisk_lifecycle_test_capture \
	rust_gendisk_lifecycle_test_count \
	rust_gendisk_lifecycle_test_failure_count \
	rust_gendisk_lifecycle_test_fail_next \
	rust_gendisk_lifecycle_test_trace_count \
	rust_gendisk_lifecycle_test_trace_at \
	finish_writeback_work \
	get_next_work_item \
	wb_do_writeback \
	wb_workfn \
	wb_start_writeback \
	wb_start_background_writeback \
	wb_wait_for_completion \
	wakeup_flusher_threads_bdi \
	wakeup_flusher_threads \
	rust_request_merge_test_reset \
	rust_request_merge_test_count \
	rust_request_merge_test_failure_count \
	rust_request_merge_test_fail_next \
	rust_request_merge_test_simulate_failure \
	alloc_netdev_dummy \
	unregister_netdevice_many_notify \
	__napi_poll \
	netif_rx_internal \
	__netif_receive_skb_core \
	__netif_receive_skb \
	netif_receive_skb_list_internal \
	netdev_core_pick_tx \
	__dev_xmit_skb \
	sch_direct_xmit \
	dequeue_skb \
	qdisc_restart \
	__qdisc_run \
	qdisc_alloc \
	udp_lib_get_port \
	udp4_hash4 \
	udp4_lib_lookup_skb \
	udp_sk_rx_dst_set \
	__udp_enqueue_schedule_skb \
	udp_skb_destructor \
	udp_destruct_common \
	udp_rcv \
	udp_send_skb \
	udp_push_pending_frames \
	udp_flush_pending_frames \
	udp_splice_eof \
	udp_recvmsg \
	udp_read_skb \
	skb_consume_udp \
	udp_ioctl \
	rust_udp_csum_init \
	rust_udp_first_packet_length \
	rust_udp_unicast_deliver \
	rust_udp_multicast_deliver \
	tcp_rcv_established \
	tcp_rcv_state_process \
	tcp_v4_rcv \
	rust_udp_test_fail_next \
	rust_udp_test_failure_count \
	rust_udp_test_reset \
	dst_destroy \
	dst_destroy_rcu \
	__filemap_add_folio \
	__filemap_remove_folio \
	filemap_remove_folio \
	alloc_skb_for_msg \
	skb_morph \
	alloc_inode \
	alloc_empty_file \
	alloc_file_clone \
	dentry_create \
	do_file_open \
	do_file_open_root \
	dput_to_list \
	dup_fd \
	exit_files \
	fdget_raw \
	fget_task \
	file_close_fd \
	file_close_fd_locked \
	fput_close \
	fput_close_sync \
	filename_lookup \
	inode_lru_list_add \
	prune_icache_sb \
	put_files_struct \
	put_super \
	super_cache_scan \
	super_cache_count \
	iterate_supers \
	ksys_sync \
	emergency_sync \
	fsnotify_group_stop_queueing \
	fsnotify_destroy_group \
	fsnotify_get_group \
	fsnotify_fasync \
	rust_fsnotify_group_test_reset \
	rust_fsnotify_group_test_scope \
	rust_fsnotify_group_test_capture \
	rust_fsnotify_group_test_fail_next \
	rust_fsnotify_group_test_failure_count \
	rust_fsnotify_group_test_count \
	rust_fsnotify_group_test_trace_count \
	rust_fsnotify_group_test_trace_at \
	rust_fsnotify_group_test_last_gfp \
	rust_fsnotify_group_test_fasync_result \
	anon_pipe_buf_try_steal \
	anon_pipe_buf_release \
	account_pipe_buffers \
	too_many_pipe_buffers_soft \
	too_many_pipe_buffers_hard \
	pipe_is_unprivileged_user \
	alloc_pipe_info \
	free_pipe_info \
	round_pipe_size \
	pipe_resize_ring \
	get_pipe_info \
	pipe_fcntl \
	anon_pipe_read \
	anon_pipe_write \
	fifo_pipe_read \
	fifo_pipe_write \
	rust_pipe_buffer_test_reset \
	rust_pipe_buffer_test_scope \
	rust_pipe_buffer_test_capture \
	rust_pipe_buffer_test_fail_next \
	rust_pipe_buffer_test_failure_count \
	rust_pipe_buffer_test_count \
	rust_pipe_buffer_test_trace_count \
	rust_pipe_buffer_test_trace_at \
	rust_inode_shrink_test_reset \
	rust_inode_shrink_test_scope \
	rust_inode_shrink_test_capture \
	rust_inode_shrink_test_fail_next \
	rust_inode_shrink_test_failure_count \
	rust_inode_shrink_test_count \
	rust_super_sync_test_reset \
	rust_super_sync_test_scope \
	rust_super_sync_test_capture \
	rust_super_sync_test_fail_next \
	rust_super_sync_test_failure_count \
	rust_super_sync_test_count \
	rust_fdtable_test_alloc_count \
	rust_fdtable_test_close_count \
	rust_fdtable_test_copy_count \
	rust_fdtable_test_fdget \
	rust_fdtable_test_fail_next \
	rust_fdtable_test_failure_count \
	rust_fdtable_test_fget \
	rust_fdtable_test_alloc_range \
	rust_fdtable_test_install \
	rust_fdtable_alloc \
	rust_fdtable_expand_files \
	rust_fdtable_fget_rcu \
	rust_fdtable_put_unused_locked \
	rust_dentry_lru_isolate \
	rust_dentry_lru_isolate_shrink \
	rust_dentry_shrink_kill \
	rust_inode_destroy \
	rust_inode_dispose_list \
	rust_inode_lru_isolate \
	rust_inode_lru_list_del \
	rust_inode_test_counter \
	rust_inode_test_fail \
	rust_inode_test_reset \
	rust_kill_super_notify \
	clone_mnt \
	filename_parentat \
	kern_path \
	mnt_clone_internal \
	mnt_make_shortterm \
	mntget \
	mntput \
	mntput_no_expire \
	rust_mnt_cleanup_delayed \
	rust_mnt_test_alloc \
	rust_mnt_test_clone \
	rust_mnt_test_counter \
	rust_mnt_test_count \
	rust_mnt_test_fail_next \
	rust_mnt_test_force_task_work \
	rust_mnt_test_flush_delayed \
	rust_mnt_test_reset \
	rust_mnt_test_synchronize_rcu \
	rust_open_test_attempts \
	rust_open_test_fail_next \
	rust_open_test_fail_retry \
	rust_open_test_flags \
	rust_open_test_reset \
	path_lookupat \
	rust_path_test_fail_lookup \
	rust_path_test_fail_parent \
	rust_path_test_lookup_attempts \
	rust_path_test_lookup_flags \
	rust_path_test_parent_attempts \
	rust_path_test_parent_flags \
	rust_path_test_reset \
	vfs_create_mount \
	vfs_lookup_open \
	vfs_open \
	vfs_read \
	vfs_write \
	sock_put \
	rust_sock_close \
	rust_socket_sk_destruct_rcu \
	rust_socket_sk_free_final \
	sk_destruct \
	__sys_socket \
	__sys_socket_file \
	__sys_bind_socket \
	connect_socket \
	inet_bind_sk \
	__inet_bind \
	__sys_listen_socket \
	__inet_listen_sk \
	inet_csk_listen_start \
	inet_csk_listen_stop \
	inet_csk_accept \
	inet_csk_reqsk_queue_add \
	tcp_conn_request_admission \
	tcp_get_syncookie_mss \
	sock_sendmsg_nosec \
	__sock_sendmsg \
	sock_recvmsg_nosec \
	__sys_sendto \
	__sys_recvfrom \
	__sys_sendmsg_sock \
	__sys_sendmsg \
	__sys_sendmmsg \
	__sys_recvmsg_sock \
	__sys_recvmsg \
	__sys_recvmmsg \
	sk_setsockopt \
	sk_getsockopt \
	rust_socket_option_test_reset \
	rust_socket_option_test_fail_next \
	rust_socket_option_test_count \
	rust_socket_option_test_failure_count \
	tcp_write_xmit \
	tcp_queue_skb \
	tcp_push \
	tcp_send_mss \
	tcp_remove_empty_skb \
	__tcp_push_pending_frames \
	tcp_push_one \
	tcp_sendmsg \
	tcp_sendmsg_locked \
	tcp_sendmsg_fastopen \
	tcp_rate_check_app_limited \
	tcp_splice_eof \
	rust_tcp_send_test_reset \
	rust_tcp_send_test_fail_next \
	rust_tcp_send_test_count \
	rust_tcp_send_test_failure_count \
	tcp_enter_memory_pressure \
	tcp_leave_memory_pressure \
	tcp_stream_memory_free \
	tcp_wmem_schedule \
	tcp_mark_push \
	tcp_skb_entail \
	tcp_write_queue_purge \
	rust_tcp_write_queue_test_reset \
	rust_tcp_write_queue_test_fail_next \
	rust_tcp_write_queue_test_count \
	rust_tcp_write_queue_test_failure_count \
	__tcp_retransmit_skb \
	tcp_retransmit_skb \
	tcp_xmit_retransmit_queue \
	rust_tcp_retransmit_test_reset \
	rust_tcp_retransmit_test_fail_next \
	rust_tcp_retransmit_test_set_copy \
	rust_tcp_retransmit_test_set_host_busy \
	rust_tcp_retransmit_test_set_transport \
	rust_tcp_retransmit_test_count \
	rust_tcp_retransmit_test_failure_count \
	tcp_clear_retrans \
	tcp_mark_skb_lost \
	tcp_rack_skb_timeout \
	tcp_rack_mark_lost \
	tcp_rack_reo_timeout \
	tcp_newreno_mark_lost \
	tcp_enter_recovery \
	rust_tcp_loss_test_reset \
	rust_tcp_loss_test_fail_next \
	rust_tcp_loss_test_count \
	rust_tcp_loss_test_failure_count \
	__tcp_close \
	tcp_close_state \
	tcp_send_fin \
	tcp_orphan_retries \
	tcp_write_timeout \
	tcp_probe_timer \
	tcp_keepalive_state \
	rust_tcp_close_timers_test_reset \
	rust_tcp_close_timers_test_fail_next \
	rust_tcp_close_timers_test_transition \
	rust_tcp_close_timers_test_observe_all \
	rust_tcp_close_timers_test_set_fin_memory_pressure \
	rust_tcp_close_timers_test_count \
	rust_tcp_close_timers_test_failure_count \
	rust_bind_connect_test_reset \
	rust_bind_connect_test_fail_next \
	rust_bind_connect_test_count \
	rust_bind_connect_test_failure_count \
	rust_listen_accept_test_reset \
	rust_listen_accept_test_fail_next \
	rust_listen_accept_test_count \
	rust_listen_accept_test_failure_count \
	rust_socket_sendmsg_recvmsg_test_reset \
	rust_socket_sendmsg_recvmsg_test_fail_next \
	rust_socket_sendmsg_recvmsg_test_count \
	rust_socket_sendmsg_recvmsg_test_failure_count \
	rust_skb_clone_fragment_test_reset \
	rust_skb_clone_fragment_test_fail_next \
	rust_skb_clone_fragment_test_count \
	rust_skb_clone_fragment_test_failure_count \
	rust_tcp_output_test_reset \
	rust_tcp_output_test_fail_next \
	rust_tcp_output_test_count \
	rust_tcp_output_test_failure_count \
	vfs_path_lookup \
	vfs_path_parent_lookup \
	rust_super_test_counter \
	rust_super_test_fail \
	rust_super_test_reset \
	rust_file_test_alloc_count \
	rust_file_test_delayed_count \
	rust_file_test_fail_next \
	rust_file_test_failure_count \
	rust_file_test_free_count \
	rust_file_test_init_count \
	rust_file_test_path_count \
	rust_file_test_queue_task_work \
	rust_file_test_release_count \
	rust_file_test_task_work_count \
	copy_namespaces \
	create_new_namespaces \
	deactivate_nsproxy \
	exec_task_namespaces \
	exit_cred_namespaces \
	exit_nsproxy_namespaces \
	get_cred_namespaces \
	nsproxy_free \
	rust_nsproxy_test_copy_count \
	rust_nsproxy_test_create_count \
	rust_nsproxy_test_fail_next \
	rust_nsproxy_test_failure_count \
	rust_nsproxy_test_free_count \
	rust_nsproxy_test_release_count \
	rust_nsproxy_test_switch_count \
	switch_cred_namespaces \
	switch_task_namespaces \
	unshare_nsproxy_namespaces \
	alloc_pid \
	attach_pid \
	change_pid \
	copy_creds \
	copy_signal \
	cred_alloc_blank \
	detach_pid \
	dup_task_struct \
	copy_process \
	rust_task_fork_control_test_entry_count \
	rust_task_fork_control_test_complete_count \
	rust_task_fork_control_test_failure_count \
	rust_task_fork_control_test_cleanup_count \
	rust_task_fork_control_test_semundo_cleanup_count \
	rust_task_fork_control_test_fail_next \
	wake_up_new_task \
	rust_fork_pub_test_entry_count \
	rust_fork_pub_test_complete_count \
	rust_fork_pub_test_stage_count \
	do_exit \
	rust_task_exit_orch_test_entry_count \
	rust_task_exit_orch_test_dead_count \
	rust_task_exit_orch_test_stage_count \
	cgroup_task_exit \
	cgroup_task_dead \
	cgroup_task_release \
	cgroup_task_free \
	rust_cgroup_task_dead_sync \
	rust_cgroup_exit_test_exit_count \
	rust_cgroup_exit_test_exit_callback_count \
	rust_cgroup_exit_test_dead_count \
	rust_cgroup_exit_test_deferred_count \
	rust_cgroup_exit_test_dead_sync_count \
	rust_cgroup_exit_test_dying_published_count \
	rust_cgroup_exit_test_release_count \
	rust_cgroup_exit_test_release_callback_count \
	rust_cgroup_exit_test_free_count \
	rust_cgroup_exit_test_free_list_count \
	cgroup_migrate_add_task \
	cgroup_taskset_first \
	cgroup_taskset_next \
	cgroup_migrate_execute \
	cgroup_migrate_vet_dst \
	cgroup_migrate_finish \
	cgroup_migrate_add_src \
	cgroup_migrate_prepare_dst \
	cgroup_migrate \
	cgroup_attach_task \
	cgroup_procs_write_start \
	cgroup_procs_write_finish \
	rust_cgroup_migration_test_reset \
	rust_cgroup_migration_test_scope \
	rust_cgroup_migration_test_capture \
	rust_cgroup_migration_test_fail_next \
	rust_cgroup_migration_test_failure_count \
	rust_cgroup_migration_test_count \
	rust_cgroup_migration_test_state_clear \
	rust_cgroup_migration_test_exercise \
	rust_cgroup_migration_test_observe_all \
	rust_helper_cgroup_migration_assert_cgroup_mutex \
	rust_helper_cgroup_migration_assert_css_set_lock \
	rust_helper_cgroup_migration_attach_lock \
	rust_helper_cgroup_migration_attach_unlock \
	rust_helper_cgroup_migration_can_be_thread_root \
	rust_helper_cgroup_migration_cset_cgroup_from_root \
	rust_helper_cgroup_migration_current_task \
	rust_helper_cgroup_migration_error_task \
	rust_helper_cgroup_migration_find_css_set \
	rust_helper_cgroup_migration_find_task_by_vpid \
	rust_helper_cgroup_migration_first_cset \
	rust_helper_cgroup_migration_first_task \
	rust_helper_cgroup_migration_freezer_migrate_task \
	rust_helper_cgroup_migration_get_css_set \
	rust_helper_cgroup_migration_get_task \
	rust_helper_cgroup_migration_init_mgctx \
	rust_helper_cgroup_migration_is_threaded \
	rust_helper_cgroup_migration_last_task \
	rust_helper_cgroup_migration_list_add_tail \
	rust_helper_cgroup_migration_list_del_init \
	rust_helper_cgroup_migration_list_empty \
	rust_helper_cgroup_migration_list_move_tail \
	rust_helper_cgroup_migration_list_splice_init \
	rust_helper_cgroup_migration_list_splice_tail_init \
	rust_helper_cgroup_migration_lock_csets \
	rust_helper_cgroup_migration_move_task \
	rust_helper_cgroup_migration_next_cset \
	rust_helper_cgroup_migration_next_task \
	rust_helper_cgroup_migration_next_thread \
	rust_helper_cgroup_migration_notify_canceled \
	rust_helper_cgroup_migration_notify_migrated \
	rust_helper_cgroup_migration_notify_migrating \
	rust_helper_cgroup_migration_on_dfl \
	rust_helper_cgroup_migration_parse_pid \
	rust_helper_cgroup_migration_per_threadgroup_enabled \
	rust_helper_cgroup_migration_prev_cset \
	rust_helper_cgroup_migration_prev_task \
	rust_helper_cgroup_migration_put_css_set \
	rust_helper_cgroup_migration_put_css_set_locked \
	rust_helper_cgroup_migration_put_task \
	rust_helper_cgroup_migration_rcu_read_lock \
	rust_helper_cgroup_migration_rcu_read_unlock \
	rust_helper_cgroup_migration_skip_task_iters \
	rust_helper_cgroup_migration_subsys \
	rust_helper_cgroup_migration_task_css_set \
	rust_helper_cgroup_migration_thread_group_leader \
	rust_helper_cgroup_migration_trace_attach \
	rust_helper_cgroup_migration_unlock_csets \
	rust_helper_cgroup_migration_valid_domain \
	rust_helper_cgroup_migration_warn_once \
	cgroup_free_root \
	cgroup_destroy_root \
	offline_css \
	css_release \
	css_killed_ref_fn \
	css_killed_work_fn \
	kill_css_sync \
	kill_css_finish \
	kill_css_finish_work_fn \
	css_release_work_fn \
	css_free_rwork_fn \
	cgroup_destroy_locked \
	rust_cgroup_release_test_reset \
	rust_cgroup_release_test_scope \
	rust_cgroup_release_test_capture \
	rust_cgroup_release_test_fail_next \
	rust_cgroup_release_test_failure_count \
	rust_cgroup_release_test_count \
	rust_cgroup_release_test_state_clear \
	rust_cgroup_release_test_exercise \
	rust_cgroup_release_test_observe_all \
	rust_helper_cgroup_release_state_assert_cgroup_mutex \
	rust_helper_cgroup_release_state_atomic_dec_online_cnt \
	rust_helper_cgroup_release_state_bpf_cgrp_storage \
	rust_helper_cgroup_release_state_bug \
	rust_helper_cgroup_release_state_cancel_release_agent \
	rust_helper_cgroup_release_state_cgroup1_pidlist_destroy \
	rust_helper_cgroup_release_state_cgroup_parent \
	rust_helper_cgroup_release_state_cgroup_put \
	rust_helper_cgroup_release_state_check_for_release \
	rust_helper_cgroup_release_state_clear_kn_priv \
	rust_helper_cgroup_release_state_clear_subsys \
	rust_helper_cgroup_release_state_css_at \
	rust_helper_cgroup_release_state_css_children_empty \
	rust_helper_cgroup_release_state_css_clear_dir \
	rust_helper_cgroup_release_state_css_from_destroy_work \
	rust_helper_cgroup_release_state_css_from_finish_work \
	rust_helper_cgroup_release_state_css_from_free_work \
	rust_helper_cgroup_release_state_css_from_ref \
	rust_helper_cgroup_release_state_css_get \
	rust_helper_cgroup_release_state_css_has_online_children \
	rust_helper_cgroup_release_state_css_idr_remove \
	rust_helper_cgroup_release_state_css_idr_replace \
	rust_helper_cgroup_release_state_css_is_dying \
	rust_helper_cgroup_release_state_css_is_online \
	rust_helper_cgroup_release_state_css_is_populated \
	rust_helper_cgroup_release_state_css_is_self \
	rust_helper_cgroup_release_state_css_put \
	rust_helper_cgroup_release_state_css_rstat_exit \
	rust_helper_cgroup_release_state_css_rstat_flush \
	rust_helper_cgroup_release_state_dec_descendants \
	rust_helper_cgroup_release_state_dec_dying_descendants \
	rust_helper_cgroup_release_state_dec_dying_subsys \
	rust_helper_cgroup_release_state_dec_frozen_descendants \
	rust_helper_cgroup_release_state_dec_root_nr_cgrps \
	rust_helper_cgroup_release_state_dec_threaded_children \
	rust_helper_cgroup_release_state_exit_root_id \
	rust_helper_cgroup_release_state_favor_dynmods \
	rust_helper_cgroup_release_state_has_tasks \
	rust_helper_cgroup_release_state_have_favordynmods \
	rust_helper_cgroup_release_state_inc_dying_descendants \
	rust_helper_cgroup_release_state_inc_dying_subsys \
	rust_helper_cgroup_release_state_is_threaded \
	rust_helper_cgroup_release_state_kernfs_destroy_root \
	rust_helper_cgroup_release_state_kernfs_put \
	rust_helper_cgroup_release_state_kernfs_remove \
	rust_helper_cgroup_release_state_kfree_cgroup \
	rust_helper_cgroup_release_state_kfree_rcu_root \
	rust_helper_cgroup_release_state_lifetime_notifier \
	rust_helper_cgroup_release_state_list_del_rcu_css \
	rust_helper_cgroup_release_state_list_del_rcu_root \
	rust_helper_cgroup_release_state_lock_cgroup \
	rust_helper_cgroup_release_state_lock_cset \
	rust_helper_cgroup_release_state_lock_drain_offline \
	rust_helper_cgroup_release_state_mark_csets_dead \
	rust_helper_cgroup_release_state_on_dfl \
	rust_helper_cgroup_release_state_percpu_ref_dying \
	rust_helper_cgroup_release_state_percpu_ref_exit \
	rust_helper_cgroup_release_state_percpu_ref_kill \
	rust_helper_cgroup_release_state_percpu_ref_kill_confirm \
	rust_helper_cgroup_release_state_psi_cgroup \
	rust_helper_cgroup_release_state_queue_free_work \
	rust_helper_cgroup_release_state_queue_killed_work \
	rust_helper_cgroup_release_state_queue_release_work \
	rust_helper_cgroup_release_state_rebind_root_subsystems \
	rust_helper_cgroup_release_state_root_count_dec \
	rust_helper_cgroup_release_state_root_links \
	rust_helper_cgroup_release_state_root_list_empty \
	rust_helper_cgroup_release_state_root_nr_cgrps_nonzero \
	rust_helper_cgroup_release_state_smp_mb \
	rust_helper_cgroup_release_state_trace_destroy_root \
	rust_helper_cgroup_release_state_trace_release \
	rust_helper_cgroup_release_state_unlock_cgroup \
	rust_helper_cgroup_release_state_unlock_cset \
	rust_helper_cgroup_release_state_wake_offline \
	rust_helper_cgroup_release_state_warn \
	__cpuhp_invoke_callback_range \
	_cpu_down \
	_cpu_up \
	cpuhp_down_callbacks \
	cpuhp_invoke_ap_callback \
	cpuhp_invoke_callback \
	cpuhp_issue_call \
	cpuhp_kick_ap \
	cpuhp_kick_ap_work \
	cpuhp_next_state \
	cpuhp_online_idle \
	cpuhp_report_idle_dead \
	cpuhp_rollback_install \
	cpuhp_thread_fun \
	cpuhp_up_callbacks \
	notify_cpu_starting \
	take_cpu_down \
	takedown_cpu \
	rust_cpu_hotplug_test_capture \
	rust_cpu_hotplug_test_count \
	rust_cpu_hotplug_test_exercise \
	rust_cpu_hotplug_test_fail_next \
	rust_cpu_hotplug_test_failure_count \
	rust_cpu_hotplug_test_multi_rollback \
	rust_cpu_hotplug_test_observe_all \
	rust_cpu_hotplug_test_reset \
	rust_cpu_hotplug_test_scope \
	rust_cpu_hotplug_test_state_clear \
	rust_helper_cpu_hotplug_state_ap_update_sync_online \
	rust_helper_cpu_hotplug_state_arch_smt_update \
	rust_helper_cpu_hotplug_state_bp_sync_dead \
	rust_helper_cpu_hotplug_state_broadcast_tick_pull \
	rust_helper_cpu_hotplug_state_bug \
	rust_helper_cpu_hotplug_state_complete_ap_thread \
	rust_helper_cpu_hotplug_state_complete_idle_dead \
	rust_helper_cpu_hotplug_state_cpu_die \
	rust_helper_cpu_hotplug_state_cpu_disable \
	rust_helper_cpu_hotplug_state_cpu_dying \
	rust_helper_cpu_hotplug_state_cpu_online \
	rust_helper_cpu_hotplug_state_cpu_present \
	rust_helper_cpu_hotplug_state_cpuhp_lock_acquire \
	rust_helper_cpu_hotplug_state_cpuhp_lock_release \
	rust_helper_cpu_hotplug_state_cpus_write_lock \
	rust_helper_cpu_hotplug_state_cpus_write_unlock \
	rust_helper_cpu_hotplug_state_current_cpu \
	rust_helper_cpu_hotplug_state_first_present_cpu \
	rust_helper_cpu_hotplug_state_housekeeping_online \
	rust_helper_cpu_hotplug_state_irq_lock_sparse \
	rust_helper_cpu_hotplug_state_irq_unlock_sparse \
	rust_helper_cpu_hotplug_state_kthread_park \
	rust_helper_cpu_hotplug_state_kthread_unpark \
	rust_helper_cpu_hotplug_state_local_irq_disable \
	rust_helper_cpu_hotplug_state_local_irq_enable \
	rust_helper_cpu_hotplug_state_lockdep_cleanup_dead_cpu \
	rust_helper_cpu_hotplug_state_lockdep_cpus_acquire \
	rust_helper_cpu_hotplug_state_lockdep_cpus_release \
	rust_helper_cpu_hotplug_state_next_present_cpu \
	rust_helper_cpu_hotplug_state_num_online_cpus \
	rust_helper_cpu_hotplug_state_per_cpu_state \
	rust_helper_cpu_hotplug_state_prepare_idle \
	rust_helper_cpu_hotplug_state_rcutree_migrate_callbacks \
	rust_helper_cpu_hotplug_state_rcutree_report_cpu_dead \
	rust_helper_cpu_hotplug_state_rcutree_report_cpu_starting \
	rust_helper_cpu_hotplug_state_report_dead_callback \
	rust_helper_cpu_hotplug_state_report_debug \
	rust_helper_cpu_hotplug_state_report_nofail \
	rust_helper_cpu_hotplug_state_set_booted_once \
	rust_helper_cpu_hotplug_state_set_cpu_dying \
	rust_helper_cpu_hotplug_state_set_tasks_frozen \
	rust_helper_cpu_hotplug_state_smp_mb \
	rust_helper_cpu_hotplug_state_step_first_node \
	rust_helper_cpu_hotplug_state_step_multi_instance \
	rust_helper_cpu_hotplug_state_step_startup_multi \
	rust_helper_cpu_hotplug_state_step_startup_single \
	rust_helper_cpu_hotplug_state_step_teardown_multi \
	rust_helper_cpu_hotplug_state_step_teardown_single \
	rust_helper_cpu_hotplug_state_stop_machine_park \
	rust_helper_cpu_hotplug_state_stop_machine_take_cpu_down \
	rust_helper_cpu_hotplug_state_stop_machine_unpark \
	rust_helper_cpu_hotplug_state_this_cpu_state \
	rust_helper_cpu_hotplug_state_tick_assert_timekeeping_handover \
	rust_helper_cpu_hotplug_state_trace_enter \
	rust_helper_cpu_hotplug_state_trace_exit \
	rust_helper_cpu_hotplug_state_trace_multi_enter \
	rust_helper_cpu_hotplug_state_wait_ap_thread \
	rust_helper_cpu_hotplug_state_wake_process \
	rust_helper_cpu_hotplug_state_warn \
	rust_helper_cpu_hotplug_state_warn_once \
	ptrace_stop \
	ptrace_notify \
	ptrace_check_attach \
	ptrace_freeze_traced \
	ptrace_unfreeze_traced \
	ptrace_attach \
	ptrace_traceme \
	ptrace_resume \
	ptrace_detach \
	__ptrace_detach \
	__ptrace_unlink \
	rust_ptrace_stop_continue_test_attach_count \
	rust_ptrace_stop_continue_test_traceme_count \
	rust_ptrace_stop_continue_test_check_attach_count \
	rust_ptrace_stop_continue_test_freeze_count \
	rust_ptrace_stop_continue_test_unlink_count \
	rust_ptrace_stop_continue_test_stop_count \
	rust_ptrace_stop_continue_test_group_stop_count \
	rust_ptrace_stop_continue_test_resume_count \
	rust_ptrace_stop_continue_test_detach_count \
	get_signal \
	rust_signal_delivery_test_reset \
	rust_signal_delivery_test_initial_count \
	rust_signal_delivery_test_cld_count \
	rust_signal_delivery_test_terminal_count \
	rust_signal_delivery_test_stop_count \
	rust_signal_delivery_test_trap_count \
	rust_signal_delivery_test_freeze_count \
	rust_signal_delivery_test_dequeue_count \
	rust_signal_delivery_test_ptrace_count \
	rust_signal_delivery_test_action_count \
	rust_signal_delivery_test_ignore_count \
	rust_signal_delivery_test_handler_count \
	rust_signal_delivery_test_default_ignore_count \
	rust_signal_delivery_test_group_stop_count \
	rust_signal_delivery_test_fatal_count \
	rust_signal_delivery_test_empty_count \
	rust_signal_delivery_test_delivery_count \
	rust_execve_transition_test_reset \
	rust_execve_transition_test_count \
	rust_execve_transition_test_fail_next \
	enqueue_task_fair \
	rust_sched_fair_enqueue_test_start_plan \
	rust_sched_fair_enqueue_test_entity_plan \
	rust_sched_fair_enqueue_test_post_plan \
	rust_sched_fair_enqueue_test_util_est \
	rust_sched_fair_enqueue_test_reset \
	rust_sched_fair_enqueue_test_count \
	rust_sched_fair_enqueue_test_failure_count \
	rust_sched_fair_enqueue_test_fail_next \
	rust_sched_fair_enqueue_test_should_fail \
	dequeue_task_fair \
	rust_sched_fair_dequeue_test_candidate \
	rust_sched_fair_dequeue_test_delay \
	rust_sched_fair_dequeue_test_hierarchy \
	rust_sched_fair_dequeue_test_rel \
	rust_sched_fair_dequeue_test_idle \
	rust_sched_fair_dequeue_test_reset \
	rust_sched_fair_dequeue_test_count \
	rust_sched_fair_dequeue_test_failure_count \
	rust_sched_fair_dequeue_test_fail_next \
	rust_sched_fair_dequeue_test_should_fail \
	__dequeue_task \
	update_curr \
	update_curr_fair \
	rust_sched_fair_runtime_test_plan \
	rust_sched_fair_runtime_test_delta \
	rust_sched_fair_runtime_test_reset \
	rust_sched_fair_runtime_test_count \
	rust_sched_fair_runtime_test_failure_count \
	rust_sched_fair_runtime_test_fail_next \
	rust_sched_fair_runtime_test_should_fail \
	__refill_cfs_bandwidth_runtime \
	start_cfs_bandwidth \
	account_cfs_rq_runtime \
	throttle_cfs_rq \
	unthrottle_cfs_rq \
	do_sched_cfs_period_timer \
	do_sched_cfs_slack_timer \
	return_cfs_rq_runtime \
	rust_cfsb_test_refill \
	rust_cfsb_test_assign \
	rust_cfsb_test_account \
	rust_cfsb_test_period \
	rust_cfsb_test_period_distribute \
	rust_cfsb_test_slack \
	rust_cfsb_test_return \
	rust_cfsb_test_start \
	rust_cfsb_test_leaf \
	rust_cfsb_test_observe_all \
	rust_cfsb_test_reset \
	rust_cfsb_test_count \
	rust_cfsb_test_failure_count \
	rust_cfsb_test_fail_next \
	rust_cfsb_test_should_fail \
	do_start_rt_bandwidth \
	start_rt_bandwidth \
	sched_rt_bandwidth_account \
	balance_runtime \
	do_sched_rt_period_timer \
	sched_rt_runtime_exceeded \
	tg_rt_schedulable \
	__rt_schedulable \
	tg_set_rt_bandwidth \
	sched_group_set_rt_runtime \
	sched_group_rt_runtime \
	sched_group_set_rt_period \
	sched_group_rt_period \
	sched_rt_can_attach \
	rust_rtg_test_runtime_us \
	rust_rtg_test_set_valid \
	rust_rtg_test_exceeded \
	rust_rtg_test_balance \
	rust_rtg_test_can_attach \
	rust_rtg_test_observe_all \
	rust_rtg_test_reset \
	rust_rtg_test_count \
	rust_rtg_test_failure_count \
	rust_rtg_test_fail_next \
	rust_rtg_test_should_fail \
	uclamp_validate \
	uclamp_reset \
	__setscheduler_uclamp \
	uclamp_idle_value \
	uclamp_rq_max_value \
	__uclamp_update_util_min_rt_default \
	uclamp_update_util_min_rt_default \
	uclamp_eff_value \
	uclamp_rq_inc_id \
	uclamp_rq_dec_id \
	uclamp_rq_inc \
	uclamp_rq_dec \
	uclamp_rq_reinc_id \
	uclamp_update_active \
	uclamp_update_active_tasks \
	cpu_util_update_eff \
	alloc_uclamp_sched_group \
	uclamp_fork \
	uclamp_post_fork \
	init_uclamp_rq \
	init_uclamp \
	rust_uclamp_test_validate \
	rust_uclamp_test_reset \
	rust_uclamp_test_request \
	rust_uclamp_test_effective \
	rust_uclamp_test_bucket_add \
	rust_uclamp_test_bucket_remove \
	rust_uclamp_test_enable \
	rust_uclamp_test_observe_all \
	rust_uclamp_test_reset_counters \
	rust_uclamp_test_count \
	rust_uclamp_test_failure_count \
	rust_uclamp_test_fail_next \
	rust_uclamp_test_should_fail \
	wake_wide \
	wake_affine \
	rust_sched_fair_wake_test_wide \
	rust_sched_fair_wake_test_idle \
	rust_sched_fair_wake_test_weight \
	rust_sched_fair_wake_test_choice \
	rust_sched_fair_wake_test_record \
	rust_sched_fair_wake_test_reset \
	rust_sched_fair_wake_test_count \
	rust_sched_fair_wake_test_failure_count \
	rust_sched_fair_wake_test_fail_next \
	rust_sched_fair_wake_test_should_fail \
	task_tick_fair \
	rust_sched_fair_tick_test_plan \
	rust_sched_fair_tick_test_observe_all \
	rust_sched_fair_tick_test_reset \
	rust_sched_fair_tick_test_count \
	rust_sched_fair_tick_test_failure_count \
	rust_sched_fair_tick_test_fail_next \
	__update_load_avg_blocked_se \
	__update_load_avg_se \
	__update_load_avg_cfs_rq \
	update_rt_rq_load_avg \
	update_dl_rq_load_avg \
	update_hw_load_avg \
	update_irq_load_avg \
	update_other_load_avgs \
	init_entity_runnable_average \
	post_init_entity_util_avg \
	rust_sched_pelt_state_test_decay \
	rust_sched_pelt_state_test_update \
	rust_sched_pelt_state_test_init \
	rust_sched_pelt_state_test_post_init \
	rust_sched_pelt_state_test_reset \
	rust_sched_pelt_state_test_fail_next \
	rust_sched_pelt_state_test_failure_count \
	rust_sched_pelt_state_test_count \
	rust_sched_pelt_state_test_state_clear \
	rust_sched_pelt_state_test_observe_all \
	sched_idle_set_state \
	cpu_idle_poll_ctrl \
	call_cpuidle_s2idle \
	call_cpuidle \
	idle_call_stop_or_retain_tick \
	cpuidle_idle_call \
	do_idle \
	cpu_in_idle \
	idle_inject_timer_fn \
	play_idle_precise \
	cpu_startup_entry \
	select_task_rq_idle \
	balance_idle \
	wakeup_preempt_idle \
	put_prev_task_idle \
	set_next_task_idle \
	pick_task_idle \
	dequeue_task_idle \
	task_tick_idle \
	switching_to_idle \
	prio_changed_idle \
	update_curr_idle \
	rust_sched_idle_state_test_play_plan \
	rust_sched_idle_state_test_plan \
	rust_sched_idle_state_test_tick_policy \
	rust_sched_idle_state_test_delta \
	rust_sched_idle_state_test_reset \
	rust_sched_idle_state_test_fail_next \
	rust_sched_idle_state_test_failure_count \
	rust_sched_idle_state_test_count \
	rust_sched_idle_state_test_state_clear \
	rust_sched_idle_state_test_exercise \
	rust_sched_idle_state_test_observe_all \
	dl_bw_visited \
	init_dl_bw \
	sched_dl_global_validate \
	init_dl_rq_bw_ratio \
	sched_dl_do_global \
	dl_cpuset_cpumask_can_shrink \
	dl_bw_manage \
	dl_bw_deactivate \
	dl_bw_alloc \
	dl_bw_free \
	replenish_dl_new_period \
	setup_new_dl_entity \
	dl_entity_overflow \
	replenish_dl_entity \
	update_dl_revised_wakeup \
	update_dl_entity \
	dl_next_period \
	start_dl_timer \
	dl_check_constrained_dl \
	dl_runtime_exceeded \
	task_contending \
	task_non_contending \
	enqueue_dl_entity \
	dequeue_dl_entity \
	enqueue_task_dl \
	dequeue_task_dl \
	task_tick_dl \
	update_curr_dl_se \
	update_curr_dl \
	rust_sched_dl_bw_test_overflow \
	rust_sched_dl_bw_test_deactivate \
	rust_sched_dl_bw_test_replenish \
	rust_sched_dl_bw_test_constrained \
	rust_sched_dl_bw_test_enqueue \
	rust_sched_dl_bw_test_dequeue \
	rust_sched_dl_bw_test_reset \
	rust_sched_dl_bw_test_fail_next \
	rust_sched_dl_bw_test_failure_count \
	rust_sched_dl_bw_test_count \
	rust_sched_dl_bw_test_state_clear \
	rust_sched_dl_bw_test_exercise \
	rust_sched_dl_bw_test_observe_all \
	account_numa_enqueue \
	account_numa_dequeue \
	task_numa_group_id \
	should_numa_migrate_memory \
	task_numa_migrate \
	numa_migrate_preferred \
	task_numa_placement \
	task_numa_free \
	task_numa_fault \
	task_numa_work \
	init_numa_balancing \
	task_tick_numa \
	update_scan_period \
	rust_sched_numa_task_weight \
	rust_sched_numa_group_weight \
	rust_sched_numa_test_reset \
	rust_sched_numa_test_scope \
	rust_sched_numa_test_capture \
	rust_sched_numa_test_fail_next \
	rust_sched_numa_test_failure_count \
	rust_sched_numa_test_count \
	rust_sched_numa_test_state_clear \
	rust_sched_numa_test_exercise \
	rust_sched_numa_test_observe_all \
	rust_sched_numa_test_scan_windows \
	rust_sched_numa_test_scaled_scan_period \
	rust_sched_numa_test_scan_period \
	rust_sched_numa_test_account_plan \
	rust_sched_numa_test_classify \
	rust_sched_numa_test_load_too_imbalanced \
	rust_sched_numa_test_scaled_cpu_faults \
	rust_sched_numa_test_update_scan_budget \
	rust_sched_numa_test_correct_idle_cpu \
	rust_sched_numa_test_compare_stop \
	psi_init \
	psi_task_change \
	psi_task_switch \
	psi_account_irqtime \
	psi_cgroup_alloc \
	psi_cgroup_free \
	cgroup_move_task \
	psi_cgroup_restart \
	psi_show \
	psi_trigger_create_rtpoll_worker \
	psi_trigger_create \
	psi_trigger_destroy \
	psi_trigger_poll \
	rust_sched_psi_test_reset \
	rust_sched_psi_test_scope \
	rust_sched_psi_test_capture \
	rust_sched_psi_test_fail_next \
	rust_sched_psi_test_failure_count \
	rust_sched_psi_test_count \
	rust_sched_psi_test_state_clear \
	rust_sched_psi_test_exercise \
	rust_sched_psi_test_observe_all \
	rust_sched_psi_test_states \
	rust_sched_psi_test_window_update \
	rust_sched_psi_test_calc_avgs \
	rust_sched_psi_test_average_plan \
	rust_sched_psi_test_trigger_plan \
	sched_set_stop_task \
	sched_stop_runnable \
	select_task_rq_stop \
	balance_stop \
	wakeup_preempt_stop \
	set_next_task_stop \
	put_prev_task_stop \
	pick_task_stop \
	enqueue_task_stop \
	dequeue_task_stop \
	task_tick_stop \
	switching_to_stop \
	prio_changed_stop \
	update_curr_stop \
	yield_task_stop \
	rust_sched_stop_test_reset \
	rust_sched_stop_test_scope \
	rust_sched_stop_test_capture \
	rust_sched_stop_test_fail_next \
	rust_sched_stop_test_failure_count \
	rust_sched_stop_test_count \
	rust_sched_stop_test_state_clear \
	rust_sched_stop_test_exercise \
	rust_sched_stop_test_observe_all \
	rust_sched_stop_test_setup_plan \
	rust_sched_stop_test_runnable_plan \
	rust_sched_stop_test_pick_plan \
	rust_sched_stop_test_prio_plan \
	rust_sched_stop_test_account_plan \
	__kthread_create_on_node \
	create_kthread \
	kthread \
	set_kthread_struct \
	free_kthread_struct \
	kthread_set_per_cpu \
	kthread_is_per_cpu \
	kthread_should_stop_or_park \
	kthread_do_exit \
	rust_kthread_test_reset \
	rust_kthread_test_scope \
	rust_kthread_test_capture \
	rust_kthread_test_fail_next \
	rust_kthread_test_failure_count \
	rust_kthread_test_count \
	rust_kthread_test_state_clear \
	rust_kthread_test_exercise \
	rust_kthread_test_observe_all \
	rust_kthread_test_create_plan \
	rust_kthread_test_park_plan \
	rust_kthread_test_unpark_plan \
	rust_kthread_test_stop_plan \
	rust_kthread_test_cpu_plan \
	rust_kthread_test_exit_plan \
	create_pid_namespace \
	delayed_free_pidns \
	destroy_pid_namespace \
	destroy_pid_namespace_work \
	copy_pid_ns \
	zap_pid_ns_processes \
	reboot_pid_ns \
	pidns_get \
	pidns_for_children_get \
	pidns_put \
	pidns_is_ancestor \
	pidns_install \
	pidns_get_parent \
	pidns_owner \
	rust_pid_namespace_test_reset \
	rust_pid_namespace_test_scope \
	rust_pid_namespace_test_capture \
	rust_pid_namespace_test_fail_next \
	rust_pid_namespace_test_failure_count \
	rust_pid_namespace_test_count \
	rust_pid_namespace_test_state_clear \
	rust_pid_namespace_test_exercise \
	rust_pid_namespace_test_observe_all \
	rust_pid_namespace_test_destroyed_count \
	rust_pid_namespace_test_copy_plan \
	rust_pid_namespace_test_install_plan \
	rust_pid_namespace_test_reboot_plan \
	rust_signal_control_test_reset \
	rust_signal_control_test_scope \
	rust_signal_control_test_capture \
	rust_signal_control_test_fail_next \
	rust_signal_control_test_failure_count \
	rust_signal_control_test_count \
	rust_signal_control_test_state_clear \
	rust_signal_control_test_exercise \
	rust_signal_control_test_observe_all \
	rust_helper_signal_control_check_set_mask \
	rust_helper_signal_control_check_clear_mask \
	rust_helper_signal_control_mb \
	rust_helper_signal_control_wake_jobctl_trapping \
	rust_helper_signal_control_warn_once \
	rust_helper_signal_control_set_stop_flags \
	rust_helper_signal_control_lock_current_sighand \
	rust_helper_signal_control_unlock_current_sighand \
	rust_helper_signal_control_lock_sighand \
	rust_helper_signal_control_unlock_sighand \
	rust_helper_signal_control_unlock_task_sighand \
	rust_helper_signal_control_clear_sigpending_flag \
	rust_helper_signal_control_flush_sigqueue_mask \
	rust_helper_signal_control_sig_kernel_only \
	rust_helper_signal_control_handler_is_ign \
	rust_helper_signal_control_sig_handler_ignored \
	rust_helper_signal_control_sig_ign \
	rust_helper_signal_control_sig_dfl \
	rust_helper_signal_control_sig_empty \
	rust_helper_signal_control_sig_add \
	rust_helper_signal_control_sig_remove_unblockable \
	rust_helper_signal_control_sig_equal \
	rust_helper_signal_control_sig_or \
	rust_helper_signal_control_sig_andnot \
	rust_helper_signal_control_clear_action_restorer \
	rust_helper_signal_control_first_thread \
	rust_helper_signal_control_next_thread \
	rust_helper_signal_control_thread_group_empty \
	rust_helper_signal_control_posix_unignore \
	rust_helper_signal_control_seccomp_mode \
	rust_helper_signal_control_copy_siginfo \
	task_set_jobctl_pending \
	task_clear_jobctl_trapping \
	task_clear_jobctl_pending \
	task_participate_group_stop \
	task_join_group_stop \
	ignore_signals \
	flush_signal_handlers \
	do_sigaction \
	__set_task_blocked \
	__set_current_blocked \
	set_current_blocked \
	check_ptrace_options \
	ptrace_setoptions \
	ptrace_getsiginfo \
	ptrace_setsiginfo \
	exchange_tids \
	exit_creds \
	free_pid \
	free_pids \
	idr_alloc \
	idr_alloc_u32 \
	idr_get_next_ul \
	__list_lru_add \
	__list_lru_del \
	list_lru_lock \
	list_lru_lock_irq \
	list_lru_lock_irqsave \
	list_lru_add_irq \
	list_lru_del \
	list_lru_unlock \
	list_lru_unlock_irq \
	list_lru_unlock_irqrestore \
	list_lru_walk_one_irq \
	rust_list_lru_memcg_state_test_failure_count \
	rust_list_lru_memcg_state_test_fail_next \
	rust_list_lru_memcg_state_test_reset \
	plist_add \
	plist_del \
	plist_requeue \
	prepare_exec_creds \
	set_cred_ucounts \
	bitmap_onto \
	bitmap_fold \
	complete_on_current_cpu \
	task_work_add \
	task_work_cancel \
	task_work_cancel_func \
	task_work_cancel_match \
	task_work_run \
	transfer_pid \
	rust_task_work_test_run_task \
	itimer_get \
	itimer_set \
	posixtimer_rearm_itimer \
	alarm_setitimer \
	cpupri_find \
	cpupri_find_fitness \
	cpupri_set \
	resched_curr \
	resched_curr_lazy \
	resched_cpu \
	set_task_cpu \
	task_curr \
	sched_task_on_rq \
	idle_cpu \
	rust_sched_rq_lock_test_plan \
	rust_sched_rq_lock_test_idle \
	rust_sched_rq_lock_test_task_state \
	rust_sched_rq_lock_test_reset \
	rust_sched_rq_lock_test_count \
	rust_sched_rq_lock_test_failure_count \
	rust_sched_rq_lock_test_fail_next \
	rust_sched_rq_lock_test_should_fail \
	rust_sched_rq_lock_test_record \
	rust_sched_fair_entity_vruntime_eligible \
	rust_sched_wake_proxy_test_set_plan \
	rust_sched_wake_proxy_test_owner_plan \
	rust_sched_wake_proxy_test_proxy_plan \
	rust_sched_wake_proxy_test_reset \
	rust_sched_wake_proxy_test_count \
	rust_sched_wake_proxy_test_failure_count \
	rust_sched_wake_proxy_test_fail_next \
	rust_sched_wake_proxy_test_should_fail \
	rust_sched_fair_entity_test_average_state \
	rust_sched_fair_entity_test_average_weight \
	rust_sched_fair_entity_test_zero_state \
	rust_sched_fair_entity_test_eligible_state \
	rust_sched_fair_entity_test_lag_state \
	rust_sched_fair_entity_test_observe_all \
	rust_sched_fair_entity_test_reset \
	rust_sched_fair_entity_test_count \
	rust_sched_fair_entity_test_failure_count \
	rust_sched_fair_entity_test_fail_next \
	rust_sched_fair_entity_test_should_fail \
	rust_sched_rt_dl_test_observe_all \
	rust_sched_rt_dl_test_reset \
	rust_sched_rt_dl_test_count \
	rust_sched_rt_dl_test_failure_count \
	rust_sched_rt_dl_test_fail_next \
	rust_sched_rt_dl_test_should_fail \
	rust_cpupri_topology_test_reset \
	rust_cpupri_topology_test_count \
	rust_cpupri_topology_test_failure_count \
	rust_cpupri_topology_test_fail_next \
	rust_mm_lifetime_state_test_reset \
	rust_mm_lifetime_state_test_count \
	rust_mm_lifetime_state_test_failure_count \
	rust_mm_lifetime_state_test_fail_next \
	rust_vma_state_test_reset \
	rust_vma_state_test_count \
	rust_vma_state_test_failure_count \
	rust_vma_state_test_fail_next \
	rust_buddy_zone_allocator_state_test_reset \
	rust_buddy_zone_allocator_state_test_count \
	rust_buddy_zone_allocator_state_test_failure_count \
	rust_buddy_zone_allocator_state_test_fail_next \
	rust_buddy_zone_allocator_state_test_last_gfp \
	rust_buddy_zone_allocator_state_test_last_order \
	rust_zone_watermark_state_test_reset \
	rust_zone_watermark_state_test_count \
	rust_zone_watermark_state_test_failure_count \
	rust_zone_watermark_state_test_fail_next \
	rust_buddy_block_selection_test_should_claim \
	rust_buddy_block_selection_test_find_order \
	rust_buddy_block_selection_test_reset \
	rust_buddy_block_selection_test_count \
	rust_buddy_block_selection_test_failure_count \
	rust_buddy_block_selection_test_fail_next \
	rust_pageblock_migratetype_state_test_is_standalone \
	rust_pageblock_migratetype_state_test_normalize \
	rust_pageblock_migratetype_state_test_decode \
	rust_pageblock_migratetype_state_test_merge \
	rust_pageblock_migratetype_state_test_update \
	rust_pageblock_migratetype_state_test_reset \
	rust_pageblock_migratetype_state_test_count \
	rust_pageblock_migratetype_state_test_failure_count \
	rust_pageblock_migratetype_state_test_fail_next \
	rust_percpu_allocator_state_test_reset \
	rust_percpu_allocator_state_test_count \
	rust_percpu_allocator_state_test_failure_count \
	rust_percpu_allocator_state_test_fail_next \
	rust_vmalloc_space_state_test_reset \
	rust_vmalloc_space_state_test_count \
	rust_vmalloc_space_state_test_failure_count \
	rust_vmalloc_space_state_test_fail_next \
	rust_vmalloc_space_state_test_set_lazy_max \
	rust_vmalloc_space_state_test_wait_for_drain \
	rust_vmalloc_space_state_test_merge \
	rust_slab_sheaf_state_test_reset \
	rust_slab_sheaf_state_test_count \
	rust_slab_sheaf_state_test_failure_count \
	rust_slab_sheaf_state_test_fail_next \
	rust_slab_sheaf_test_barn_exchange \
	rust_slab_sheaf_test_object \
	rust_slab_cache_shrink_state_test_reset \
	rust_slab_cache_shrink_state_test_count \
	rust_slab_cache_shrink_state_test_failure_count \
	rust_slab_cache_shrink_state_test_fail_next \
	rust_memcg_obj_charge_state_test_reset \
	rust_memcg_obj_charge_state_test_count \
	rust_memcg_obj_charge_state_test_failure_count \
	rust_memcg_obj_charge_state_test_fail_next \
	rust_memcg_lru_state_test_reset \
	rust_memcg_lru_state_test_count \
	rust_memcg_lru_state_test_failure_count \
	rust_memcg_lru_state_test_fail_next \
	rust_memcg_lru_test_normalize \
	rust_memcg_lru_test_reparent_pair \
	rust_memcg_lru_test_reparent_generation \
	rust_memcg_lru_test_release_one \
	rust_swap_slot_state_test_reset \
	rust_swap_slot_state_test_count \
	rust_swap_slot_state_test_failure_count \
	rust_swap_slot_state_test_fail_next \
	rust_mhs_test_section_map_get \
	rust_mhs_test_section_map_set \
	rust_mhs_test_set_dry_run \
	rust_mhs_test_reset \
	rust_mhs_test_count \
	rust_mhs_test_failure_count \
	rust_mhs_test_fail_next \
	rust_folio_page_cache_state_test_reset \
	rust_folio_page_cache_state_test_count \
	rust_reclaim_migration_writeback_state_test_reset \
	rust_reclaim_migration_writeback_state_test_count \
	rust_reclaim_migration_writeback_state_test_force_maybe_swapped \
	rust_sched_hotplug_test_edge \
	rust_sched_hotplug_test_find_hop \
	rust_sched_hotplug_test_llc_decision \
	rust_sched_hotplug_test_adjust_max_lid \
	rust_sched_hotplug_test_observe_stage \
	rust_sched_hotplug_test_reset \
	rust_sched_hotplug_test_count \
	rust_sched_hotplug_test_failure_count \
	rust_sched_hotplug_test_fail_next \
	rust_sched_hotplug_test_should_fail \
	rust_sched_load_test_calc_load \
	rust_sched_load_test_calc_load_n \
	rust_sched_load_test_time_before \
	rust_sched_load_test_fold \
	rust_sched_load_test_global \
	rust_sched_load_test_catchup \
	rust_sched_load_test_tick \
	rust_sched_load_test_observe_stage \
	rust_sched_load_test_reset \
	rust_sched_load_test_count \
	rust_sched_load_test_failure_count \
	rust_sched_load_test_fail_next \
	rust_sched_load_test_should_fail \
	select_task_rq \
	wake_up_if_idle \
	wake_q_add \
	wake_q_add_safe \
	wake_up_q \
	wake_up_state \
	kset_init \
	enqueue_task \
	dequeue_task \
	put_prev_task \
	set_next_task \
	put_prev_set_next_task \
	prev_balance \
	pick_task \
	task_state_match \
	ttwu_state_match \
	ttwu_runnable \
	ttwu_do_activate \
	block_task \
	wakeup_preempt \
	try_to_wake_up \
	exit_mmap \
	dup_mmap \
	do_vmi_align_munmap \
	do_vmi_munmap \
	__vm_munmap \
	do_munmap \
	copy_mm \
	mm_init \
	dma_pool_create_node \
	dma_pool_destroy \
	dma_pool_alloc \
	dma_pool_free \
	dmam_pool_create \
	dmam_pool_destroy \
	activate_task \
	deactivate_task \
	next_signal \
	dequeue_synchronous_signal \
	recalc_sigpending_tsk \
	calculate_sigpending \
	signal_wake_up_state \
	exit_signals \
	exit_notify \
	release_task \
	prepare_signal \
	complete_signal \
	__send_signal_locked \
	irq_work_needs_cpu \
	irq_work_queue_on \
	irq_work_single \
	irq_work_tick \
	rust_irq_work_run_lazy \
	__tasklet_schedule \
	__tasklet_hi_schedule \
	tasklet_action \
	tasklet_hi_action \
	tasklet_setup \
	tasklet_init \
	tasklet_kill \
	tasklet_unlock \
	tasklet_unlock_wait \
	tasklet_unlock_spin_wait \
	rust_tasklet_test_reset \
	rust_tasklet_test_count \
	ep_events_available \
	ep_start_scan \
	ep_done_scan \
	ep_poll_callback \
	ep_deliver_event \
	ep_send_events \
	rust_eventpoll_ready_list_test_reset \
	rust_eventpoll_ready_list_test_count \
	do_epoll_ctl \
	do_epoll_ctl_file \
	eventpoll_release_file \
	ep_insert \
	ep_modify \
	ep_remove \
	ep_drain_pollwaits \
	ep_drain_tree \
	ep_clear_and_put \
	ep_free \
	rust_epoll_watch_state_test_reset \
	rust_epoll_watch_state_test_count \
	rust_epoll_watch_state_test_failure_count \
	rust_epoll_watch_state_test_fail_next \
	__handle_irq_event_percpu \
	__irq_wake_thread \
	handle_irq_event \
	handle_irq_event_percpu \
	note_interrupt \
	noirqdebug_setup \
	check_irq_resend \
	clear_irq_resend \
	irq_resend_init \
	resend_irqs \
	irq_domain_instantiate \
	irq_domain_remove \
	irq_domain_update_bus_token \
	irq_domain_create_simple \
	irq_domain_create_legacy \
	irq_find_matching_fwspec \
	irq_set_default_domain \
	irq_get_default_domain \
	rust_irq_domain_state_test_reset \
	rust_irq_domain_state_test_fail_next \
	rust_irq_domain_state_test_fail_stage \
	rust_irq_domain_state_test_failures \
	rust_irq_domain_state_test_count \
	rust_irq_domain_state_test_state_clear \
	rust_irq_domain_state_test_observe_all \
	irq_can_set_affinity \
	irq_can_set_affinity_usr \
	irq_do_set_affinity \
	irq_affinity_schedule_notify_work \
	irq_set_affinity_locked \
	irq_update_affinity_desc \
	irq_set_affinity \
	irq_force_affinity \
	__irq_apply_affinity_hint \
	irq_set_affinity_notifier \
	irq_setup_affinity \
	irq_set_vcpu_affinity \
	rust_irq_affinity_state_test_reset \
	rust_irq_affinity_state_test_fail_next \
	rust_irq_affinity_state_test_fail_stage \
	rust_irq_affinity_state_test_failures \
	rust_irq_affinity_state_test_count \
	rust_irq_affinity_state_test_state_clear \
	rust_irq_affinity_state_test_observe_all \
	irq_wake_thread \
	irq_thread \
	irq_wait_for_interrupt \
	irq_thread_check_affinity \
	irq_thread_fn \
	irq_forced_thread_fn \
	irq_finalize_oneshot \
	irq_wake_secondary \
	irq_thread_set_ready \
	wake_threads_waitq \
	wake_up_and_wait_for_irq_thread_ready \
	irq_setup_forced_threading \
	setup_irq_thread \
	irq_thread_dtor \
	irq_stop_thread \
	rust_irq_thread_state_test_reset \
	rust_irq_thread_state_test_fail_next \
	rust_irq_thread_state_test_fail_stage \
	rust_irq_thread_state_test_failures \
	rust_irq_thread_state_test_count \
	rust_irq_thread_state_test_state_clear \
	rust_irq_thread_state_test_observe_all \
	clockevent_delta2ns \
	clockevents_switch_state \
	clockevents_shutdown \
	clockevents_tick_resume \
	clockevents_program_event \
	__clockevents_try_unbind \
	__clockevents_unbind \
	clockevents_unbind \
	clockevents_unbind_device \
	clockevents_register_device \
	clockevents_config_and_register \
	__clockevents_update_freq \
	clockevents_update_freq \
	clockevents_handle_noop \
	__clockevents_exchange_device \
	clockevents_exchange_device \
	clockevents_suspend \
	clockevents_resume \
	tick_offline_cpu \
	clockevent_state_test_register_action \
	clockevent_state_test_unbind_action \
	clockevent_state_test_offline_action \
	rust_clockevent_state_test_reset \
	rust_clockevent_state_test_fail_next \
	rust_clockevent_state_test_fail_stage \
	rust_clockevent_state_test_failures \
	rust_clockevent_state_test_count \
	rust_clockevent_state_test_state_clear \
	rust_clockevent_state_test_observe_all \
	__timekeeping_inject_offset \
	timekeeping_inject_offset \
	timekeeping_warp_clock \
	__timekeeping_set_tai_offset \
	tk_set_xtime \
	tk_xtime_add \
	tk_set_wall_to_mono \
	tk_update_sleep_time \
	timekeeping_restore_shadow \
	timekeeping_update_from_shadow \
	timekeeping_forward_now \
	__timekeeping_inject_sleeptime \
	timekeeping_inject_sleeptime64 \
	rust_timekeeping_write_test_reset \
	rust_timekeeping_write_test_set_active \
	rust_timekeeping_write_test_fail_next \
	rust_timekeeping_write_test_failure_count \
	rust_timekeeping_write_test_count \
	rust_timekeeping_write_test_set_tz \
	rust_timekeeping_write_test_tz \
	rust_timekeeping_write_test_persistent_local \
	rust_timekeeping_write_test_set_suspend_timing_needed \
	rust_timekeeping_write_test_suspend_timing_needed \
	rust_timekeeping_write_test_observe_all \
	rust_timekeeping_write_test_trace_count \
	rust_timekeeping_write_test_trace_at \
	rust_timekeeping_write_test_critical_locked \
	rust_timekeeping_write_test_critical_seq \
	rust_timekeeping_write_test_wall_after_unlock \
	clockid_to_kclock \
	common_timer_create \
	posix_timer_fn \
	posix_timer_queue_signal \
	__posixtimer_deliver_signal \
	posixtimer_deliver_signal \
	common_hrtimer_rearm \
	common_hrtimer_remaining \
	common_hrtimer_forward \
	common_timer_get \
	common_hrtimer_arm \
	common_hrtimer_try_to_cancel \
	common_timer_wait_running \
	timer_wait_running \
	posix_timer_set_common \
	common_timer_set \
	common_timer_del \
	posix_timer_clock_state_test_set_active_timer \
	posix_timer_clock_state_test_active_timer \
	posix_timer_clock_state_test_active_any \
	posix_timer_clock_state_test_init_timer \
	posix_timer_clock_state_test_cleanup_timer \
	posix_timer_clock_state_test_lock_is_locked \
	posix_timer_clock_state_test_set_valid \
	posix_timer_clock_state_test_select \
	posix_timer_clock_state_test_clock_cpu \
	posix_timer_clock_state_test_clock_dynamic \
	posix_timer_clock_state_test_clock_realtime \
	posix_timer_clock_state_test_clock_monotonic \
	rust_posix_timer_clock_state_test_reset \
	rust_posix_timer_clock_state_test_fail_next \
	rust_posix_timer_clock_state_test_failures \
	rust_posix_timer_clock_state_test_count \
	rust_posix_timer_clock_state_test_state_clear \
	rust_posix_timer_clock_state_test_observe_all \
	rust_posix_timer_clock_state_test_trace_count \
	rust_posix_timer_clock_state_test_trace_at \
	rust_posix_timer_clock_state_test_critical_locked \
	swake_up_all_locked \
	__prepare_to_swait \
	__finish_swait \
	__wake_up_on_current_cpu \
	__wake_up_pollfree \
	__var_wake_key \
	var_wake_function \
	rust_rwsem_read_fast \
	rust_rwsem_read_trylock \
	rust_rwsem_reader_slow_steal \
	rust_rwsem_write_fast \
	rust_rwsem_write_unqueued \
	rust_rwsem_write_slow \
	rust_rwsem_set_writer_owner \
	rust_rwsem_cond_wake \
	rust_rwsem_owner \
	rust_rwsem_is_reader_owned \
	rust_rwsem_up_read \
	rust_rwsem_up_write \
	rust_rwsem_downgrade_write \
	__percpu_init_rwsem \
	percpu_free_rwsem \
	__percpu_down_read \
	percpu_is_read_locked \
	percpu_down_write \
	percpu_up_write \
	__percpu_up_read \
	rust_percpu_rwsem_wake_function \
	rust_percpu_rwsem_state_test_reset \
	rust_percpu_rwsem_state_test_fail_next \
	rust_percpu_rwsem_state_test_fail_stage \
	rust_percpu_rwsem_state_test_failures \
	rust_percpu_rwsem_state_test_count \
	rust_percpu_rwsem_state_test_run \
	rust_percpu_rwsem_state_test_state_clear \
	rust_percpu_rwsem_state_test_observe_all \
	stop_machine_cpuslocked \
	stop_machine \
	stop_core_cpuslocked \
	stop_machine_from_inactive_cpu \
	rust_stop_machine_multi_cpu_stop \
	rust_stop_machine_state_test_reset \
	rust_stop_machine_state_test_fail_next \
	rust_stop_machine_state_test_fail_stage \
	rust_stop_machine_state_test_failures \
	rust_stop_machine_state_test_count \
	rust_stop_machine_state_test_force_early_boot \
	rust_stop_machine_state_test_force_inactive \
	rust_stop_machine_state_test_state_clear \
	rust_stop_machine_state_test_observe_all \
	mutex_get_owner \
	mutex_lock_io \
	mutex_lock_nested \
	_mutex_lock_nest_lock \
	_mutex_lock_killable \
	mutex_lock_interruptible_nested \
	mutex_lock_io_nested \
	ww_mutex_lock \
	ww_mutex_lock_interruptible \
	rust_mutex_is_locked \
	rust_mutex_get_owner \
	rust_mutex_trylock_fast \
	rust_mutex_unlock_fast \
	rust_mutex_trylock_common \
	rust_mutex_unlock_prepare \
	rust_mutex_handoff_if_requested \
	rust_mutex_read_owner \
	rust_mutex_try_cmpxchg_owner_acquire \
	rust_mutex_try_cmpxchg_owner_release \
	rust_mutex_current \
	rust_mutex_warn_bad_trylock_flags \
	rust_mutex_warn_bad_unlock \
	rust_mutex_force_handoff \
	rust_hrtimer_active \
	rust_hrtimer_active_select \
	rust_hrtimer_callback_enter \
	rust_hrtimer_callback_exit \
	rust_hrtimer_cancel \
	rust_hrtimer_check_user_timer \
	rust_hrtimer_clock_base_next_expired \
	rust_hrtimer_enqueue \
	rust_hrtimer_force_reprogram \
	rust_hrtimer_force_reprogram_select \
	rust_hrtimer_forward \
	rust_hrtimer_get_next_event \
	rust_hrtimer_interrupt \
	rust_hrtimer_interrupt_advance \
	rust_hrtimer_interrupt_hang_expiry \
	rust_hrtimer_interrupt_select \
	rust_hrtimer_interrupt_softirq_due \
	rust_hrtimer_keep_base \
	rust_hrtimer_prefer_local_select \
	rust_hrtimer_prepare_expiry \
	rust_hrtimer_rearm_deferred_locked \
	rust_hrtimer_rearm_deferred_select \
	rust_hrtimer_rearm_pending \
	rust_hrtimer_remove \
	rust_hrtimer_reprogram \
	rust_hrtimer_reprogram_device \
	rust_hrtimer_requeue_same_base \
	rust_hrtimer_run_queues \
	rust_hrtimer_setup \
	rust_hrtimer_setup_select \
	rust_hrtimer_start_range_ns \
	rust_hrtimer_start_reprogram_select \
	rust_hrtimer_suitable_target \
	rust_hrtimer_switch_base \
	rust_hrtimer_switch_base_to \
	rust_hrtimer_target_base \
	rust_hrtimer_target_base_select \
	rust_hrtimer_try_to_cancel \
	rust_hrtimer_try_to_cancel_locked \
	rust_hrtimer_update_needs_ipi \
	rust_hrtimer_update_next_event \
	rust_hrtimer_user_expiry_select \
	hrtimer_interrupt \
	hrtimer_run_queues \
	__hrtimer_rearm_deferred \
	hrtimer_get_next_event \
	hrtimer_next_event_without \
	hrtimer_cancel_wait_running \
	timerfd_triggered \
	timerfd_setup_cancel \
	timerfd_canceled \
	timerfd_get_remaining \
	timerfd_restart \
	timerfd_setup \
	timerfd_release \
	timerfd_poll \
	timerfd_read_iter \
	do_timerfd_settime \
	do_timerfd_gettime \
	rust_timerfd_create \
	rust_timerfd_settime \
	rust_timerfd_gettime \
	rust_timerfd_state_test_reset \
	rust_timerfd_state_test_count \
	rust_timerfd_state_test_failure_count \
	rust_timerfd_state_test_fail_next \
	rust_timerfd_state_test_create \
	rust_timerfd_state_test_cancel \
	rust_timerfd_state_test_trigger \
	rust_timerfd_state_test_cancel_state \
	rust_timerfd_state_test_read \
	rust_timerfd_state_test_observe_all \
	alarm_init \
	alarm_start_timer \
	alarm_try_to_cancel \
	alarm_cancel \
	alarm_forward \
	alarm_forward_now \
	alarm_expires_remaining \
	alarmtimer_fired \
	alarm_clock_getres \
	alarm_clock_get_ktime \
	alarm_clock_timespec \
	alarm_timer_create \
	alarm_timer_arm \
	rust_alarmtimer_state_test_reset \
	rust_alarmtimer_state_test_count \
	rust_alarmtimer_state_test_failure_count \
	rust_alarmtimer_state_test_fail_next \
	rust_alarmtimer_state_test_clock_type \
	rust_alarmtimer_state_test_type_valid \
	rust_alarmtimer_state_test_arm \
	rust_alarmtimer_state_test_observe_all \
	posix_cputimers_group_init \
	update_rlimit_cpu \
	thread_group_sample_cputime \
	posix_cpu_clock_getres \
	posix_cpu_clock_set \
	posix_cpu_clock_get \
	posix_cpu_timer_create \
	posix_cpu_timer_set \
	posix_cpu_timer_get \
	posix_cpu_timer_del \
	posix_cpu_timer_rearm \
	posix_cpu_timers_exit \
	posix_cpu_timers_exit_group \
	clear_posix_cputimers_work \
	posix_cputimers_init_work \
	set_process_cpu_timer \
	watchdog_check_skew_remote \
	watchdog_check_skew \
	clocksource_watchdog \
	clocksource_watchdog_work \
	clocksource_reset_watchdog \
	clocksource_resume_watchdog \
	clocksource_enqueue_watchdog \
	clocksource_select_watchdog \
	clocksource_dequeue_watchdog \
	__clocksource_watchdog_kthread \
	clocksource_watchdog_kthread \
	clocksource_is_watchdog \
	clocksource_mark_unstable \
	clocksource_touch_watchdog \
	clocksource_watchdog_test_node_empty \
	clocksource_watchdog_test_frequency_result \
	rust_clocksource_wd_test_reset \
	rust_clocksource_wd_test_count \
	rust_clocksource_wd_test_failure_count \
	rust_clocksource_wd_test_fail_next \
	rust_clocksource_wd_test_take_failure \
	rust_clocksource_wd_test_observe_all \
	tick_install_broadcast_device \
	tick_is_broadcast_device \
	tick_broadcast_update_freq \
	tick_device_uses_broadcast \
	tick_receive_broadcast \
	tick_broadcast_control \
	tick_set_periodic_handler \
	tick_broadcast_offline \
	tick_suspend_broadcast \
	tick_resume_check_broadcast \
	tick_resume_broadcast \
	tick_check_oneshot_broadcast_this_cpu \
	__tick_broadcast_oneshot_control \
	tick_broadcast_switch_to_oneshot \
	hotplug_cpu__broadcast_tick_pull \
	tick_broadcast_oneshot_active \
	tick_broadcast_oneshot_available \
	tick_broadcast_test_check_device \
	tick_broadcast_test_control_action \
	tick_broadcast_test_enter_action \
	tick_broadcast_test_exit_action \
	tick_broadcast_test_uses_broadcast_action \
	tick_broadcast_test_dead_cpu_pull \
	rust_tick_broadcast_test_reset \
	rust_tick_broadcast_test_count \
	rust_tick_broadcast_test_failure_count \
	rust_tick_broadcast_test_fail_next \
	rust_tick_broadcast_test_observe_all \
	__ktime_get_real_seconds \
	ktime_get_coarse_real_ts64_mg \
	ktime_get_real_ts64_mg \
	ktime_get_update_offsets_now \
	timekeeping_read_test_offset_time \
	timekeeping_read_test_leap_offset \
	timekeeping_read_test_multigrain_pick \
	rust_timekeeping_read_test_reset \
	rust_timekeeping_read_test_count \
	rust_timekeeping_read_test_failure_count \
	rust_timekeeping_read_test_fail_next \
	rust_timekeeping_read_test_observe_all \
	rust_timekeeping_read_test_record_stage \
	rust_timekeeping_read_test_fail_requested \
	rust_timekeeping_read_test_failure \
	really_probe \
	rust_driver_probe_test_reset \
	rust_driver_probe_test_count \
	rust_driver_probe_test_failure_count \
	rust_driver_probe_test_fail_next \
	rust_driver_probe_test_take_failure \
	rust_driver_probe_test_normalize \
	rust_driver_probe_test_unwind \
	rust_driver_probe_test_observe_concurrent \
	rust_posix_cpu_timer_state_test_reset \
	rust_posix_cpu_timer_state_test_count \
	rust_posix_cpu_timer_state_test_failure_count \
	rust_posix_cpu_timer_state_test_fail_next \
	rust_posix_cpu_timer_state_test_bump \
	rust_posix_cpu_timer_state_test_observe_all \
	futex_wake \
	futex_wake_op \
	__futex_wait \
	futex_wait \
	futex_requeue \
	futex_wait_requeue_pi \
	futex_lock_pi_atomic \
	futex_lock_pi \
	futex_unlock_pi \
	rust_rtmutex_try_to_take_transition \
	rust_workqueue_get_unbound_pool \
	rust_workqueue_put_unbound_pool \
	init_rescuer \
	release_rescuer \
	rescuer_rebind \
	send_mayday \
	pool_mayday_timeout \
	assign_rescuer_work \
	rescuer_thread \
	rust_workqueue_rescuer_state_test_reset \
	rust_workqueue_rescuer_state_test_fail_next \
	rust_workqueue_rescuer_state_test_fail_stage \
	rust_workqueue_rescuer_state_test_failures \
	rust_workqueue_rescuer_state_test_count \
	rust_workqueue_rescuer_state_test_state_clear \
	rust_workqueue_rescuer_state_test_observe_all \
	__queue_work \
	process_one_work \
	call_rcu \
	call_rcu_hurry \
	rcu_do_batch \
	synchronize_rcu \
	get_completed_synchronize_rcu_full \
	get_state_synchronize_rcu \
	get_state_synchronize_rcu_full \
	start_poll_synchronize_rcu \
	start_poll_synchronize_rcu_full \
	poll_state_synchronize_rcu \
	poll_state_synchronize_rcu_full \
	cond_synchronize_rcu \
	cond_synchronize_rcu_full \
	synchronize_rcu_expedited \
	start_poll_synchronize_rcu_expedited \
	start_poll_synchronize_rcu_expedited_full \
	cond_synchronize_rcu_expedited \
	cond_synchronize_rcu_expedited_full \
	rust_rcu_gp_state_test_reset \
	rust_rcu_gp_state_test_fail_next \
	rust_rcu_gp_state_test_fail_stage \
	rust_rcu_gp_state_test_failures \
	rust_rcu_gp_state_test_count \
	rust_rcu_gp_state_test_run \
	rust_rcu_gp_state_test_policy \
	rust_rcu_gp_state_test_state_clear \
	rust_rcu_gp_state_test_observe_all \
	synchronize_srcu \
	synchronize_srcu_expedited \
	get_state_synchronize_srcu \
	start_poll_synchronize_srcu \
	poll_state_synchronize_srcu \
	srcu_expedite_current \
	srcu_batches_completed \
	rust_srcu_gp_state_test_reset \
	rust_srcu_gp_state_test_fail_next \
	rust_srcu_gp_state_test_fail_stage \
	rust_srcu_gp_state_test_failures \
	rust_srcu_gp_state_test_count \
	rust_srcu_gp_state_test_run \
	rust_srcu_gp_state_test_policy \
	rust_srcu_gp_state_test_state_clear \
	rust_srcu_gp_state_test_observe_all \
	call_rcu_tasks \
	synchronize_rcu_tasks \
	rcu_barrier_tasks \
	show_rcu_tasks_classic_gp_kthread \
	rcu_tasks_torture_stats_print \
	get_rcu_tasks_gp_kthread \
	rcu_tasks_get_gp_data \
	exit_tasks_rcu_start \
	exit_tasks_rcu_finish \
	rust_rcu_tasks_kthread_entry \
	rust_rcu_tasks_timer_entry \
	rust_rcu_tasks_work_entry \
	rust_rcu_tasks_state_test_reset \
	rust_rcu_tasks_state_test_fail_next \
	rust_rcu_tasks_state_test_fail_stage \
	rust_rcu_tasks_state_test_failures \
	rust_rcu_tasks_state_test_count \
	rust_rcu_tasks_state_test_run \
	rust_rcu_tasks_state_test_state_clear \
	rust_rcu_tasks_state_test_observe_all \
	rust_workqueue_pool_test_create \
	rust_futex_test_wake_entry \
	rust_futex_test_wake_limit \
	rust_futex_test_wait_step \
	rust_futex_test_reset \
	rust_futex_test_count \
	rust_futex_test_failure_count \
	rust_futex_test_fail_next \
	rust_futex_requeue_test_action \
	rust_futex_requeue_test_limit \
	rust_futex_requeue_test_proxy_step \
	rust_futex_requeue_test_reset \
	rust_futex_requeue_test_count \
	rust_futex_requeue_test_failure_count \
	rust_futex_requeue_test_fail_next \
	rust_futex_pi_owner_test_attach_action \
	rust_futex_pi_owner_test_state_action \
	rust_futex_pi_owner_test_update_action \
	rust_futex_pi_owner_test_reset \
	rust_futex_pi_owner_test_count \
	rust_futex_pi_owner_test_failure_count \
	rust_futex_pi_owner_test_fail_next \
	rust_futex_pi_state_test_handoff_action \
	rust_futex_pi_state_test_reset \
	rust_futex_pi_state_test_count \
	rust_futex_pi_state_test_failure_count \
	rust_futex_pi_state_test_fail_next \
	exit_robust_list \
	compat_exit_robust_list \
	rust_futex_robust_test_plan \
	rust_futex_robust_test_observe_all \
	rust_futex_robust_test_reset \
	rust_futex_robust_test_count \
	rust_futex_robust_test_failure_count \
	rust_futex_robust_test_fail_next \
	rust_rtmutex_pi_transition_test_steal_action \
	rust_rtmutex_pi_transition_test_reset \
	rust_rtmutex_pi_transition_test_count \
	rust_rtmutex_pi_transition_test_failure_count \
	rust_rtmutex_pi_transition_test_fail_next \
	rust_workqueue_pool_test_reset \
	rust_workqueue_pool_test_count \
	rust_workqueue_pool_test_failure_count \
	rust_workqueue_pool_test_fail_next \
	rust_workqueue_work_test_reset \
	rust_workqueue_work_test_count \
	rust_workqueue_work_test_failure_count \
	rust_workqueue_work_test_fail_next \
	rust_rcu_callback_test_reset \
	rust_rcu_callback_test_count \
	rust_rcu_callback_test_failure_count \
	rust_rcu_callback_test_fail_next \
	start_creating \
	start_creating_killable \
	start_creating_noperm \
	start_creating_dentry \
	vfs_create \
	rust_namei_create_test_reset \
	rust_namei_create_test_count \
	rust_namei_create_test_failure_count \
	rust_namei_create_test_fail_next \
	vfs_link \
	vfs_symlink \
	rust_namei_link_symlink_test_reset \
	rust_namei_link_symlink_test_count \
	rust_namei_link_symlink_test_failure_count \
	rust_namei_link_symlink_test_fail_next \
	start_removing \
	start_removing_killable \
	start_removing_noperm \
	start_removing_dentry \
	vfs_unlink \
	rust_namei_remove_test_reset \
	rust_namei_remove_test_count \
	rust_namei_remove_test_failure_count \
	rust_namei_remove_test_fail_next \
	start_renaming \
	start_renaming_dentry \
	start_renaming_two_dentries \
	end_renaming \
	vfs_rename \
	copy_mnt_ns \
	mntns_install \
	path_umount \
	umount_tree \
	rust_unmount_test_reset \
	rust_unmount_test_count \
	rust_unmount_test_failure_count \
	rust_unmount_test_fail_next \
	rust_unmount_test_tree \
	do_truncate \
	notify_change \
	rust_truncate_test_reset \
	rust_truncate_test_count \
	rust_truncate_test_failure_count \
	rust_truncate_test_fail_next \
	rust_mount_ns_test_reset \
	rust_mount_ns_test_count \
	rust_mount_ns_test_failure_count \
	rust_mount_ns_test_fail_next \
	rust_namei_rename_start_no_permission \
	rust_namei_rename_test_reset \
	rust_namei_rename_test_count \
	rust_namei_rename_test_failure_count \
	rust_namei_rename_test_fail_next \
	get_free_pages_noprof \
	get_zeroed_page_noprof \
	free_pages_exact \
	folio_mapping \
	folio_flush_mapping \
	folio_inode \
	mapping_large_folio_support \
	mapping_pmd_folio_support \
	mapping_max_folio_size \
	remove_mapping \
	check_move_unevictable_folios \
	folio_free_swap \
	rust_reclaim_migration_writeback_remove_mapping \
	rust_skb_fragment_test_reset \
	rust_skb_fragment_test_fail_next \
	rust_skb_fragment_test_force_high_order_failure \
	rust_skb_fragment_test_force_xdp_frags \
	rust_skb_fragment_test_count \
	rust_skb_fragment_test_failure_count

# Rust-defined public symbols whose metadata remains in C because the
# non-GPL list above only covers ordinary exports.
rust_c_gpl_exports := \
	mutex_destroy \
	__devm_mutex_init \
	free_vm_area \
	netdev_is_rx_handler_busy \
	netdev_rx_handler_register \
	netdev_rx_handler_unregister \
	validate_xmit_skb_list \
	__udp4_lib_lookup \
	udp4_lib_lookup \
	udp4_hwcsum \
	__inet_accept \
	skb_append_pagefrags

rust_c_gpl_exports += \
	sched_numa_find_nth_cpu \
	kfree_nolock \
	sysfs_create_file_ns \
	sysfs_create_files \
	sysfs_add_file_to_group \
	sysfs_chmod_file \
	sysfs_break_active_protection \
	sysfs_unbreak_active_protection \
	sysfs_remove_file_ns \
	sysfs_remove_file_self \
	sysfs_remove_files \
	sysfs_remove_file_from_group \
	sysfs_create_bin_file \
	sysfs_remove_bin_file \
	vfs_test_lock \
	vfs_lock_file \
	vfs_cancel_lock \
	vfs_inode_has_locks \
	evict_inodes \
	fsnotify_put_group \
	fsnotify_alloc_group \
	__bio_add_page \
	bio_add_virt_nofail \
	bio_add_folio_nofail \
	bio_add_vmalloc_chunk \
	bio_add_vmalloc \
	__bio_release_pages \
	bio_submit_split_bioset \
	bio_split_io_at \
	__bio_integrity_action \
	fs_bio_integrity_generate \
	blk_bio_list_merge \
	blk_mq_sched_try_merge

# Preserve the ordinary export class of these Rust-defined networking
# entries.
rust_non_gpl_exports += \
	udp_set_csum \
	kernel_bind \
	kernel_connect \
	inet_bind \
	inet_dgram_connect \
	__inet_stream_connect \
	inet_stream_connect \
	kernel_listen \
	kernel_accept \
	inet_listen \
	inet_accept \
	sock_sendmsg \
	kernel_sendmsg \
	sock_recvmsg \
	kernel_recvmsg \
	skb_coalesce_rx_frag \
	skb_pp_cow_data \
	skb_cow_data_for_xdp \
	alloc_skb_with_frags \
	skb_page_frag_refill \
	nf_register_net_hook \
	nf_unregister_net_hook \
	nf_register_net_hooks \
	nf_unregister_net_hooks \
	nf_hook_slow \
	nf_hook_slow_list

# Keep native netfilter verdict controls unexported.
rust_unexported_symbols += \
	rust_nf_verdict_test_reset \
	rust_nf_verdict_test_scope \
	rust_nf_verdict_test_capture \
	rust_nf_verdict_test_suppress_warn \
	rust_nf_verdict_test_queue_next \
	rust_nf_verdict_test_failure_count \
	rust_nf_verdict_test_count \
	rust_nf_verdict_test_trace_count \
	rust_nf_verdict_test_trace_at

# Preserve the module-restricted GPL metadata of native netfilter
# connection-tracking entries.
rust_c_gpl_exports += \
	nf_conntrack_find_get \
	nf_conntrack_tuple_taken \
	nf_conntrack_hash_check_insert \
	__nf_conntrack_confirm \
	nf_ct_delete \
	nf_ct_kill_acct

# Keep native netfilter connection-tracking controls unexported.
rust_unexported_symbols += \
	rust_nf_ct_state_gc_expired \
	rust_nf_ct_test_reset \
	rust_nf_ct_test_scope \
	rust_nf_ct_test_capture \
	rust_nf_ct_test_suppress_warn \
	rust_nf_ct_test_force_chain_limit \
	rust_nf_ct_test_force_delete_failure \
	rust_nf_ct_test_failure_count \
	rust_nf_ct_test_count \
	rust_nf_ct_test_trace_count \
	rust_nf_ct_test_trace_at

# Preserve the ordinary export class of native netlink message entries.
rust_non_gpl_exports += \
	__nlmsg_put \
	netlink_ack \
	netlink_rcv_skb \
	nlmsg_notify

# Preserve the ordinary export class of native BIO vector entries.
rust_non_gpl_exports += \
	bio_add_page \
	bio_add_folio \
	bio_copy_data \
	bio_free_pages \
	__bio_advance \
	bio_split_to_limits \
	bio_integrity_alloc \
	bio_integrity_add_page \
	bio_integrity_trim \
	bio_integrity_prep \
	elv_bio_merge_ok \
	blk_mq_unique_tag

# Preserve the ordinary export class of native writeback I/O entries.
rust_non_gpl_exports += \
	sync_inode_metadata \
	write_inode_now

# Preserve the ordinary export class of native timekeeping read entries.
rust_non_gpl_exports += \
	ktime_get_real_ts64 \
	ktime_get_raw_ts64 \
	ktime_get_coarse_real_ts64 \
	ktime_get_coarse_ts64

# Preserve the ordinary export class of the native timekeeper write entry.
rust_non_gpl_exports += \
	do_settimeofday64

# Preserve the ordinary export class of the native memory-locking entry.
rust_non_gpl_exports += \
	can_do_mlock

# Preserve the ordinary export class of native kernel-thread lifecycle
# entries.
rust_non_gpl_exports += \
	kthread_create_on_cpu \
	kthread_stop \
	kthread_stop_put \
	kthread_should_stop

# Preserve the ordinary export class of native signal-control entries.
rust_non_gpl_exports += \
	flush_signals \
	kernel_sigaction \
	sigprocmask

# Preserve the ordinary export class of native pipe-buffer entry state.
rust_non_gpl_exports += \
	generic_pipe_buf_try_steal \
	generic_pipe_buf_get \
	generic_pipe_buf_release

# Preserve the ordinary export class of native filesystem-context entries.
rust_non_gpl_exports += \
	vfs_parse_fs_param_source \
	vfs_parse_fs_param \
	vfs_parse_fs_qstr \
	vfs_parse_monolithic_sep \
	generic_parse_monolithic \
	vfs_dup_fs_context \
	fs_context_for_mount \
	fs_context_for_submount \
	put_fs_context

# Keep native filesystem-context state entries and controls unexported.
rust_unexported_symbols += \
	fs_context_for_reconfigure \
	fc_drop_locked \
	parse_monolithic_mount_data \
	vfs_clean_context \
	finish_clean_context \
	rust_fs_context_test_reset \
	rust_fs_context_test_scope \
	rust_fs_context_test_capture \
	rust_fs_context_test_fail_next \
	rust_fs_context_test_failure_count \
	rust_fs_context_test_count \
	rust_fs_context_test_trace_count \
	rust_fs_context_test_trace_at

# Preserve the ordinary export class of native poll/select entries.
rust_non_gpl_exports += \
	poll_initwait \
	poll_freewait

# Keep native poll/select state, bridge, and test symbols unexported.
rust_unexported_symbols += \
	select_estimate_accuracy \
	poll_select_set_timeout \
	core_sys_select \
	rust_poll_select_do_select \
	rust_poll_select_do_poll \
	rust_poll_select_do_sys_poll \
	rust_poll_select_do_restart_poll \
	rust_poll_select_kern_select \
	rust_poll_select_pselect \
	rust_poll_select_poll \
	rust_poll_select_ppoll \
	rust_poll_select_compat_select \
	rust_poll_select_compat_pselect \
	rust_poll_select_compat_ppoll \
	rust_poll_select_test_reset \
	rust_poll_select_test_scope \
	rust_poll_select_test_capture \
	rust_poll_select_test_fail_next \
	rust_poll_select_test_failure_count \
	rust_poll_select_test_count \
	rust_poll_select_test_trace_count \
	rust_poll_select_test_trace_at

# Preserve the ordinary export class of native socket-memory entries.
rust_non_gpl_exports += \
	__sk_mem_schedule \
	__sk_mem_reclaim

# Keep native socket-memory entries and controls unexported.
rust_unexported_symbols += \
	__sk_mem_raise_allocated \
	__sk_mem_reduce_allocated \
	__sk_charge \
	rust_socket_memory_test_reset \
	rust_socket_memory_test_scope \
	rust_socket_memory_test_capture \
	rust_socket_memory_test_fail_next \
	rust_socket_memory_test_failure_count \
	rust_socket_memory_test_count \
	rust_socket_memory_test_trace_count \
	rust_socket_memory_test_trace_at

# Preserve the ordinary export class of native socket-receive-queue entries.
rust_non_gpl_exports += \
	__sock_queue_rcv_skb \
	sock_queue_rcv_skb_reason \
	__sk_receive_skb \
	skb_queue_purge_reason \
	skb_queue_head \
	skb_queue_tail \
	skb_try_coalesce

# Keep native socket-receive-queue controls unexported.
rust_unexported_symbols += \
	rust_socket_receive_queue_test_reset \
	rust_socket_receive_queue_test_scope \
	rust_socket_receive_queue_test_capture \
	rust_socket_receive_queue_test_fail_next \
	rust_socket_receive_queue_test_failure_count \
	rust_socket_receive_queue_test_count \
	rust_socket_receive_queue_test_trace_count \
	rust_socket_receive_queue_test_trace_at

# Preserve the ordinary export class of native socket-error entries.
rust_non_gpl_exports += \
	sk_error_report \
	sock_queue_err_skb \
	sock_dequeue_err_skb \
	sock_recv_errqueue

# Keep the active-error clear entry and controls unexported.
rust_unexported_symbols += \
	sock_error \
	rust_socket_error_test_reset \
	rust_socket_error_test_scope \
	rust_socket_error_test_capture \
	rust_socket_error_test_fail_next \
	rust_socket_error_test_failure_count \
	rust_socket_error_test_count \
	rust_socket_error_test_trace_count \
	rust_socket_error_test_trace_at

# Preserve the ordinary export class of native socket-filter execution.
rust_non_gpl_exports += \
	sk_filter_trim_cap

# Preserve the module-restricted GPL metadata of native socket-filter entries.
rust_c_gpl_exports += \
	sk_attach_filter \
	sk_detach_filter

# Keep socket-filter lifecycle entries and controls unexported.
rust_unexported_symbols += \
	__sk_filter_release \
	sk_filter_release_rcu \
	sk_filter_release \
	__sk_filter_charge \
	sk_filter_charge \
	sk_filter_uncharge \
	__sk_attach_prog \
	rust_socket_filter_test_reset \
	rust_socket_filter_test_scope \
	rust_socket_filter_test_capture \
	rust_socket_filter_test_fail_next \
	rust_socket_filter_test_failure_count \
	rust_socket_filter_test_count \
	rust_socket_filter_test_trace_count \
	rust_socket_filter_test_trace_at

# Preserve the ordinary export classes of native socket-wake entries.
rust_non_gpl_exports += \
	sk_send_sigurg \
	sock_wake_async

# Preserve the ordinary export class of the native IPv4 route allocator.
rust_non_gpl_exports += \
	rt_dst_alloc

# Preserve the module-restricted GPL metadata of native IPv4 route entries.
rust_c_gpl_exports += \
	ip_route_output_key_hash \
	ip_route_output_flow \
	ipv4_update_pmtu \
	ipv4_redirect

# Keep other native IPv4 route entries and controls unexported.
rust_unexported_symbols += \
	__mkroute_output \
	ip_route_output_key_hash_rcu \
	__ip_rt_update_pmtu \
	rust_ipv4_route_lookup_test_reset \
	rust_ipv4_route_lookup_test_scope \
	rust_ipv4_route_lookup_test_capture \
	rust_ipv4_route_lookup_test_fail_next \
	rust_ipv4_route_lookup_test_failure_count \
	rust_ipv4_route_lookup_test_count \
	rust_ipv4_route_lookup_test_trace_count \
	rust_ipv4_route_lookup_test_trace_at

# Preserve the ordinary export classes of native gendisk lifecycle entries.
rust_non_gpl_exports += \
	__blk_alloc_disk \
	device_add_disk \
	del_gendisk \
	put_disk

# Preserve the module-restricted GPL metadata of native gendisk entries.
rust_c_gpl_exports += \
	add_disk_fwnode \
	blk_mark_disk_dead

# Preserve the ordinary export classes of native component entries.
rust_non_gpl_exports += \
	component_match_add_release \
	component_match_add_typed

# Preserve the module-restricted GPL metadata of native component entries.
rust_c_gpl_exports += \
	component_compare_of \
	component_release_of \
	component_compare_dev \
	component_compare_dev_name \
	component_master_add_with_match \
	component_master_del \
	component_master_is_bound \
	component_unbind_all \
	component_bind_all \
	component_add_typed \
	component_add \
	component_del

# Keep native component bindings and controls unexported.
rust_unexported_symbols += \
	component_match_devres_release \
	rust_component_framework_state_test_reset \
	rust_component_framework_state_test_capture \
	rust_component_framework_state_test_count \
	rust_component_framework_state_test_failure_count \
	rust_component_framework_state_test_fail_next \
	rust_component_framework_state_test_trace_count \
	rust_component_framework_state_test_trace_at

# Preserve the module-restricted GPL metadata of native power-domain entries.
rust_c_gpl_exports += \
	pm_genpd_add_device \
	pm_genpd_remove_device \
	pm_genpd_add_subdomain \
	pm_genpd_remove_subdomain \
	pm_genpd_remove \
	dev_pm_genpd_set_next_wakeup \
	dev_pm_genpd_get_next_hrtimer \
	dev_pm_genpd_synced_poweroff \
	dev_pm_genpd_set_hwmode \
	dev_pm_genpd_get_hwmode \
	dev_pm_genpd_rpm_always_on \
	dev_pm_genpd_is_on \
	dev_pm_genpd_suspend \
	dev_pm_genpd_resume

# Preserve the module-restricted GPL metadata of native uevent entries.
rust_c_gpl_exports += \
	kobject_uevent_env \
	kobject_uevent

# Keep native uevent callbacks, synthetic events, bridges, and controls
# unexported.
rust_unexported_symbols += \
	kobject_synth_uevent \
	dev_uevent_filter \
	dev_uevent_name \
	dev_uevent \
	rust_device_uevent_state_test_reset \
	rust_device_uevent_state_test_scope \
	rust_device_uevent_state_test_capture \
	rust_device_uevent_state_test_count \
	rust_device_uevent_state_test_failure_count \
	rust_device_uevent_state_test_fail_next \
	rust_device_uevent_state_test_trace_count \
	rust_device_uevent_state_test_trace_at \
	rust_device_uevent_state_test_zap_modalias_env

# Keep native firmware-loader entries, bridges, and controls unexported.
rust_unexported_symbols += \
	__allocate_fw_priv \
	__free_fw_priv \
	__fw_load_abort \
	__fw_state_check \
	__fw_state_set \
	__fw_state_wait_common \
	__lookup_fw_priv \
	alloc_lookup_fw_priv \
	assign_fw \
	firmware_fallback_sysfs \
	firmware_loading_timeout \
	free_fw_priv \
	fw_abort_batch_reqs \
	fw_fallback_set_cache_timeout \
	fw_fallback_set_default_timeout \
	fw_force_sysfs_fallback \
	fw_load_abort \
	fw_load_from_user_helper \
	fw_load_sysfs_fallback \
	fw_run_sysfs_fallback \
	fw_state_aborted \
	fw_state_done \
	fw_state_init \
	fw_state_is_aborted \
	fw_state_is_done \
	fw_state_is_loading \
	fw_state_start \
	fw_state_wait \
	fw_sysfs_wait_timeout \
	kill_pending_fw_fallback_reqs \
	rust_firmware_load_state_test_capture \
	rust_firmware_load_state_test_fail_next \
	rust_firmware_load_state_test_failure_count \
	rust_firmware_load_state_test_reset \
	rust_firmware_load_state_test_scope \
	rust_firmware_load_state_test_stage_count \
	rust_firmware_load_state_test_trace_at \
	rust_firmware_load_state_test_trace_count

# Preserve the module-restricted GPL metadata of native attribute-group
# entries.
rust_c_gpl_exports += \
	sysfs_create_group \
	sysfs_create_groups \
	sysfs_update_groups \
	sysfs_update_group \
	sysfs_remove_group \
	sysfs_remove_groups \
	sysfs_merge_group \
	sysfs_unmerge_group \
	device_add_groups \
	device_remove_groups \
	devm_device_add_group

# Keep internal native attribute-group entries and controls unexported.
rust_unexported_symbols += \
	sysfs_remove_group_files \
	sysfs_first_visible \
	sysfs_create_group_files \
	sysfs_internal_create_group \
	sysfs_internal_create_groups \
	device_add_attrs \
	device_remove_attrs \
	devm_attr_group_remove \
	rust_device_attribute_group_state_test_reset \
	rust_device_attribute_group_state_test_scope \
	rust_device_attribute_group_state_test_capture \
	rust_device_attribute_group_state_test_count \
	rust_device_attribute_group_state_test_failure_count \
	rust_device_attribute_group_state_test_fail_next \
	rust_device_attribute_group_state_test_trace_count \
	rust_device_attribute_group_state_test_trace_at

# Keep internal native driver asynchronous-probe entries and controls
# unexported.
rust_unexported_symbols += \
	save_async_options \
	driver_allows_async_probing \
	__device_attach_driver \
	__device_attach_async_helper \
	__device_attach \
	device_initial_probe \
	__driver_attach_async_helper \
	__driver_attach \
	rust_driver_async_probe_state_test_reset \
	rust_driver_async_probe_state_test_scope \
	rust_driver_async_probe_state_test_capture \
	rust_driver_async_probe_state_test_count \
	rust_driver_async_probe_state_test_failure_count \
	rust_driver_async_probe_state_test_fail_next \
	rust_driver_async_probe_state_test_trace_count \
	rust_driver_async_probe_state_test_trace_at

# Keep native power-domain controls unexported.
rust_unexported_symbols += \
	rust_power_domain_state_add_device_locked \
	rust_power_domain_state_add_subdomain_locked \
	rust_power_domain_state_remove_device \
	rust_power_domain_state_remove_domain_locked \
	rust_power_domain_state_remove_subdomain_locked \
	rust_power_domain_state_sync_resume_locked \
	rust_power_domain_state_sync_suspend_locked \
	rust_power_domain_state_test_reset \
	rust_power_domain_state_test_capture \
	rust_power_domain_state_test_count \
	rust_power_domain_state_test_failure_count \
	rust_power_domain_state_test_fail_next \
	rust_power_domain_state_test_trace_count \
	rust_power_domain_state_test_trace_at

# Preserve the ordinary export classes of native GRO aggregate entries.
rust_non_gpl_exports += \
	__gro_flush \
	gro_find_receive_by_type \
	gro_find_complete_by_type \
	gro_receive_skb \
	napi_gro_frags

# Keep internal native GRO aggregate entries and controls unexported.
rust_unexported_symbols += \
	gro_init \
	gro_cleanup \
	skb_gro_receive \
	skb_gro_receive_list \
	gro_complete \
	__gro_flush_chain \
	gro_list_prepare \
	gro_try_pull_from_frag0 \
	gro_flush_oldest \
	dev_gro_receive \
	gro_skb_finish \
	napi_reuse_skb \
	napi_frags_finish \
	napi_frags_skb \
	rust_gro_aggregate_test_reset \
	rust_gro_aggregate_test_scope \
	rust_gro_aggregate_test_capture \
	rust_gro_aggregate_test_fail_next \
	rust_gro_aggregate_test_failure_count \
	rust_gro_aggregate_test_count \
	rust_gro_aggregate_test_trace_count \
	rust_gro_aggregate_test_trace_at

# Preserve the ordinary export classes of native GSO segment entries.
rust_non_gpl_exports += \
	skb_eth_gso_segment \
	skb_mac_gso_segment \
	__skb_gso_segment

# Preserve the module-restricted GPL metadata of native GSO segment entries.
rust_c_gpl_exports += \
	skb_gso_validate_network_len \
	skb_gso_validate_mac_len \
	skb_segment_list \
	skb_segment

# Keep native GSO segment controls unexported.
rust_unexported_symbols += \
	rust_gso_segment_test_reset \
	rust_gso_segment_test_scope \
	rust_gso_segment_test_capture \
	rust_gso_segment_test_fail_next \
	rust_gso_segment_test_failure_count \
	rust_gso_segment_test_count \
	rust_gso_segment_test_trace_count \
	rust_gso_segment_test_trace_at

# Preserve the ordinary export classes of native IPv6 route entries.
rust_non_gpl_exports += \
	ip6_dst_alloc \
	rt6_lookup

# Preserve the module-restricted GPL metadata of native IPv6 route entries.
rust_c_gpl_exports += \
	ip6_route_lookup \
	ip6_pol_route \
	ip6_route_input_lookup \
	ip6_route_input \
	ip6_route_output_flags \
	ip6_update_pmtu \
	ip6_redirect

# Keep internal IPv6 route entries and controls unexported.
rust_unexported_symbols += \
	ip6_pol_route_lookup \
	ip6_pol_route_input \
	ip6_pol_route_output \
	__ip6_rt_update_pmtu \
	rust_ipv6_route_lookup_test_reset \
	rust_ipv6_route_lookup_test_scope \
	rust_ipv6_route_lookup_test_capture \
	rust_ipv6_route_lookup_test_fail_next \
	rust_ipv6_route_lookup_test_failure_count \
	rust_ipv6_route_lookup_test_count \
	rust_ipv6_route_lookup_test_trace_count \
	rust_ipv6_route_lookup_test_trace_at

# Keep default socket-wake callbacks and controls unexported.
rust_unexported_symbols += \
	sock_def_wakeup \
	sock_def_error_report \
	sock_def_readable \
	sock_def_write_space \
	sock_def_write_space_wfree \
	rust_socket_wake_test_reset \
	rust_socket_wake_test_scope \
	rust_socket_wake_test_capture \
	rust_socket_wake_test_fail_next \
	rust_socket_wake_test_failure_count \
	rust_socket_wake_test_count \
	rust_socket_wake_test_trace_count \
	rust_socket_wake_test_trace_at

# Keep native socket-cgroup entries and controls unexported.
rust_unexported_symbols += \
	cgroup_sk_alloc \
	cgroup_sk_clone \
	cgroup_sk_free \
	__receive_sock \
	rust_socket_cgroup_test_reset \
	rust_socket_cgroup_test_scope \
	rust_socket_cgroup_test_capture \
	rust_socket_cgroup_test_in_interrupt \
	rust_socket_cgroup_test_fail_next \
	rust_socket_cgroup_test_failure_count \
	rust_socket_cgroup_test_count \
	rust_socket_cgroup_test_trace_count \
	rust_socket_cgroup_test_trace_at

# Preserve the module-restricted GPL metadata of native elevator-registration
# entries.
rust_c_gpl_exports += \
	elv_register \
	elv_unregister

# Preserve the module-restricted GPL metadata of the native NUMA lookup.
rust_c_gpl_exports += \
	get_task_policy

# Preserve the module-restricted GPL metadata of the OOM notifier entries.
rust_c_gpl_exports += \
	register_oom_notifier \
	unregister_oom_notifier

# Preserve the module-restricted GPL metadata of the native PSI memory-stall
# entries.
rust_c_gpl_exports += \
	psi_memstall_enter \
	psi_memstall_leave

# Preserve the module-restricted GPL metadata of native kernel-thread
# lifecycle entries.
rust_c_gpl_exports += \
	kthread_park \
	kthread_unpark \
	kthread_parkme \
	kthread_should_park \
	kthread_freezable_should_stop

# Preserve the module-restricted GPL metadata of the native PID namespace
# release entry.
rust_c_gpl_exports += \
	put_pid_ns

# Preserve the ordinary export class of native usermode-helper entries.
rust_non_gpl_exports += \
	call_usermodehelper_setup \
	call_usermodehelper_exec \
	call_usermodehelper

# Preserve the module-restricted GPL metadata of native usermode-helper
# read-lock entries.
rust_c_gpl_exports += \
	usermodehelper_read_trylock \
	usermodehelper_read_lock_wait \
	usermodehelper_read_unlock

# Preserve the ordinary export class of native key lifecycle entries.
rust_non_gpl_exports += \
	key_payload_reserve \
	key_instantiate_and_link \
	key_reject_and_link \
	key_put \
	key_lookup \
	key_create_or_update \
	key_create \
	key_update \
	key_revoke \
	key_invalidate \
	generic_key_instantiate

# Preserve the module-restricted GPL metadata of the native timeout entry.
rust_c_gpl_exports += \
	key_set_timeout

# Preserve the module-restricted GPL metadata of native BPF program
# reference entries.
rust_c_gpl_exports += \
	bpf_prog_add \
	bpf_prog_sub \
	bpf_prog_inc \
	bpf_prog_inc_not_zero \
	bpf_prog_get_type_dev \
	bpf_prog_put \
	bpf_prog_free

# Preserve the module-restricted GPL metadata of native crypto transform
# entries.
rust_c_gpl_exports += \
	__crypto_alloc_tfm \
	crypto_alloc_base \
	crypto_create_tfm_node \
	crypto_alloc_tfm_node \
	crypto_destroy_tfm \
	crypto_spawn_tfm \
	crypto_spawn_tfm2

# Preserve the GPL-only DMA_BUF namespace metadata of native DMA-buf buffer
# lifecycle entries.
rust_c_gpl_exports += \
	dma_buf_export \
	dma_buf_fd \
	dma_buf_fd_install \
	dma_buf_get \
	dma_buf_put

# Preserve the GPL-only metadata of native common-clock notifier entries.
rust_c_gpl_exports += \
	clk_notifier_register \
	clk_notifier_unregister \
	devm_clk_notifier_register

# Preserve the GPL-only metadata of native reset-control entries.
rust_c_gpl_exports += \
	reset_control_reset \
	reset_control_bulk_reset \
	reset_control_rearm \
	reset_control_assert \
	reset_control_bulk_assert \
	reset_control_deassert \
	reset_control_bulk_deassert \
	reset_control_status \
	reset_control_acquire \
	reset_control_bulk_acquire \
	reset_control_release \
	reset_control_bulk_release \
	reset_control_put \
	reset_control_bulk_put \
	__reset_control_bulk_get \
	__devm_reset_control_get \
	__devm_reset_control_bulk_get \
	__device_reset \
	fwnode_reset_control_array_get \
	devm_reset_control_array_get

# Preserve the GPL-only metadata of native GPIO descriptor-state entries.
rust_c_gpl_exports += \
	fwnode_gpiod_get_index \
	gpiod_get \
	gpiod_get_optional \
	gpiod_get_index \
	gpiod_get_index_optional \
	gpiod_get_array \
	gpiod_get_array_optional \
	gpiod_put \
	gpiod_put_array \
	gpiochip_request_own_desc \
	gpiochip_free_own_desc \
	devm_gpiod_get \
	devm_gpiod_get_optional \
	devm_gpiod_get_index \
	devm_fwnode_gpiod_get_index \
	devm_gpiod_get_index_optional \
	devm_gpiod_get_array \
	devm_gpiod_get_array_optional \
	devm_gpiod_put \
	devm_gpiod_unhinge \
	devm_gpiod_put_array

# Preserve the GPL-only metadata of native regulator handle entries.
rust_c_gpl_exports += \
	regulator_get \
	regulator_get_exclusive \
	regulator_get_optional \
	regulator_put \
	regulator_bulk_get \
	regulator_bulk_free \
	devm_regulator_get \
	devm_regulator_get_exclusive \
	devm_regulator_get_optional \
	devm_regulator_put \
	devm_regulator_bulk_get \
	devm_regulator_bulk_get_exclusive \
	devm_regulator_bulk_get_const \
	devm_regulator_bulk_put

# Preserve the GPL-only metadata of native PHY provider-registry entries.
rust_c_gpl_exports += \
	__of_phy_provider_register \
	__devm_of_phy_provider_register \
	of_phy_provider_unregister \
	devm_of_phy_provider_unregister

# Keep internal native DMA-buf lifecycle entries and test controls
# unexported.
rust_unexported_symbols += \
	__dma_buf_list_add \
	__dma_buf_list_del \
	dma_buf_iter_begin \
	dma_buf_iter_next \
	dma_buf_file_release \
	dma_buf_release \
	rust_dmabuf_buffer_lifecycle_test_reset \
	rust_dmabuf_buffer_lifecycle_test_count \
	rust_dmabuf_buffer_lifecycle_test_failure_count \
	rust_dmabuf_buffer_lifecycle_test_fail_next

# Keep the internal native common-clock notifier entry and test controls
# unexported.
rust_unexported_symbols += \
	__clk_notify \
	rust_clock_notifier_test_reset \
	rust_clock_notifier_test_count \
	rust_clock_notifier_test_failure_count \
	rust_clock_notifier_test_fail_next \
	rust_clock_notifier_test_notifier_count

# Keep internal native reset-control entries and test controls unexported.
rust_unexported_symbols += \
	reset_control_state_get_internal \
	reset_control_state_detach_controller \
	rust_reset_control_test_reset \
	rust_reset_control_test_count \
	rust_reset_control_test_failure_count \
	rust_reset_control_test_fail_next \
	rust_reset_control_test_refcount

# Keep internal native GPIO descriptor entries and test controls unexported.
rust_unexported_symbols += \
	gpiod_find_and_request \
	gpiod_request_commit \
	gpiod_request \
	gpiod_free_commit \
	gpiod_free \
	gpiod_configure_flags \
	gpiod_hog \
	rust_gpio_descriptor_test_reset \
	rust_gpio_descriptor_test_count \
	rust_gpio_descriptor_test_failure_count \
	rust_gpio_descriptor_test_fail_next

# Keep internal native regulator handle entries and test controls unexported.
rust_unexported_symbols += \
	_regulator_get_common_check \
	_regulator_get_common \
	_regulator_get \
	create_regulator \
	destroy_regulator \
	_regulator_put \
	_regulator_bulk_get \
	_devm_regulator_get \
	_devm_regulator_bulk_get \
	rust_regulator_handle_test_reset \
	rust_regulator_handle_test_count \
	rust_regulator_handle_test_failure_count \
	rust_regulator_handle_test_fail_next

# Keep the internal native PHY provider entry and test controls unexported.
rust_unexported_symbols += \
	of_phy_provider_lookup \
	rust_phy_provider_registry_test_reset \
	rust_phy_provider_registry_test_count \
	rust_phy_provider_registry_test_failure_count \
	rust_phy_provider_registry_test_fail_next

# Keep native crypto transform test controls unexported.
rust_unexported_symbols += \
	rust_crypto_transform_state_test_reset \
	rust_crypto_transform_state_test_count \
	rust_crypto_transform_state_test_failure_count \
	rust_crypto_transform_state_test_fail_next

# Keep internal native BPF program entries and test controls unexported.
rust_unexported_symbols += \
	bpf_prog_get \
	bpf_prog_get_ok \
	bpf_prog_get_curr_or_next \
	bpf_prog_by_id \
	bpf_prog_release \
	__bpf_prog_put \
	__bpf_prog_put_noref \
	__bpf_prog_put_rcu \
	__bpf_prog_put_rcu_tasks \
	bpf_prog_put_deferred \
	bpf_prog_free_deferred \
	__bpf_prog_free \
	rust_bpf_prog_ref_state_test_reset \
	rust_bpf_prog_ref_state_test_count \
	rust_bpf_prog_ref_state_test_failure_count \
	rust_bpf_prog_ref_state_test_fail_next \
	rust_bpf_prog_ref_state_test_simulate_failure

# Preserve the namespace metadata of the native BPF map fd lookup entry.
rust_non_gpl_exports += \
	bpf_map_get

# Preserve the module-restricted GPL metadata of native BPF map lifecycle
# entries.
rust_c_gpl_exports += \
	bpf_map_put \
	bpf_map_inc \
	bpf_map_inc_with_uref \
	bpf_map_inc_not_zero

# Keep internal native BPF map entries and test controls unexported.
rust_unexported_symbols += \
	bpf_map_put_with_uref \
	bpf_map_release \
	bpf_map_free_deferred \
	bpf_map_free_rcu_gp \
	bpf_map_free \
	bpf_map_get_with_uref \
	__bpf_map_inc_not_zero \
	bpf_map_get_curr_or_next \
	rust_bpf_map_lifecycle_test_reset \
	rust_bpf_map_lifecycle_test_count \
	rust_bpf_map_lifecycle_test_failure_count \
	rust_bpf_map_lifecycle_test_fail_next \
	rust_bpf_map_lifecycle_test_simulate_failure

# Keep the final GC entry and test controls unexported.
rust_unexported_symbols += \
	key_gc_unused_keys \
	rust_key_lifecycle_test_reset \
	rust_key_lifecycle_test_count \
	rust_key_lifecycle_test_failure_count \
	rust_key_lifecycle_test_fail_next \
	rust_key_lifecycle_test_simulate_failure

# Keep internal native usermode-helper entries and controls unexported.
rust_unexported_symbols += \
	__usermodehelper_set_disable_depth \
	__usermodehelper_disable \
	helper_lock \
	helper_unlock \
	call_usermodehelper_freeinfo \
	umh_complete \
	call_usermodehelper_exec_async \
	call_usermodehelper_exec_sync \
	call_usermodehelper_exec_work \
	proc_cap_handler \
	rust_usermode_helper_state_test_reset \
	rust_usermode_helper_state_test_count \
	rust_usermode_helper_state_test_failure_count \
	rust_usermode_helper_state_test_fail_next

# Keep native qspinlock slow-path test controls unexported.
rust_unexported_symbols += \
	rust_qspinlock_slowpath_test_reset \
	rust_qspinlock_slowpath_test_count \
	rust_qspinlock_slowpath_test_failure_count \
	rust_qspinlock_slowpath_test_fail_next

# Keep native OSQ queue entries and KUnit controls unexported.
rust_unexported_symbols += \
	osq_lock \
	osq_unlock \
	rust_osq_wait_queue_test_reset \
	rust_osq_wait_queue_test_count \
	rust_osq_wait_queue_test_failure_count \
	rust_osq_wait_queue_test_fail_next

# Keep the native PI-chain transition and KUnit controls internal.
rust_unexported_symbols += \
	rt_mutex_adjust_prio_chain \
	rust_rtmutex_pi_chain_state_test_reset \
	rust_rtmutex_pi_chain_state_test_count \
	rust_rtmutex_pi_chain_state_test_failure_count \
	rust_rtmutex_pi_chain_state_test_fail_next

# Keep the native mutex slow transitions and KUnit controls internal.
rust_unexported_symbols += \
	rust_mutex_lock_slow \
	rust_mutex_unlock_slow \
	rust_mutex_slowpath_state_test_reset \
	rust_mutex_slowpath_state_test_count \
	rust_mutex_slowpath_state_test_failure_count \
	rust_mutex_slowpath_state_test_fail_next

# Keep the native rwsem wake transitions and KUnit controls internal.
rust_unexported_symbols += \
	rust_rwsem_down_read_slowpath \
	rust_rwsem_down_write_slowpath \
	rust_rwsem_wake \
	rust_rwsem_downgrade_wake \
	rust_rwsem_wake_state_test_reset \
	rust_rwsem_wake_state_test_count \
	rust_rwsem_wake_state_test_failure_count \
	rust_rwsem_wake_state_test_fail_next

# Keep generic softirq production entries and KUnit controls unexported.
rust_unexported_symbols += \
	open_softirq \
	__raise_softirq_irqoff \
	raise_softirq_irqoff \
	raise_softirq \
	do_softirq \
	__do_softirq \
	handle_softirqs \
	invoke_softirq \
	softirq_init \
	raise_ktimers_thread \
	run_ksoftirqd \
	ksoftirqd_should_run \
	run_ktimerd \
	ktimerd_should_run \
	ktimerd_setup \
	rust_softirq_action_state_test_open \
	rust_softirq_action_state_test_raise_irqoff \
	rust_softirq_action_state_test_raise \
	rust_softirq_action_state_test_do \
	rust_softirq_action_state_test_handle \
	rust_softirq_action_state_test_invoke \
	rust_softirq_action_state_test_run_ksoftirqd \
	rust_softirq_action_state_test_run_ktimerd

# Keep sparse IRQ descriptor reference entries and KUnit controls internal.
rust_unexported_symbols += \
	irq_desc_ref_init \
	irq_desc_get_ref \
	irq_desc_put_ref \
	irq_desc_free_rcu \
	delayed_free_desc \
	irq_kobj_release \
	rust_irq_descriptor_ref_state_test_reset \
	rust_irq_descriptor_ref_state_test_init \
	rust_irq_descriptor_ref_state_test_get \
	rust_irq_descriptor_ref_state_test_put \
	rust_irq_descriptor_ref_state_test_schedule \
	rust_irq_descriptor_ref_state_test_delayed \
	rust_irq_descriptor_ref_state_test_final

# Keep IRQ chip transitions and KUnit controls internal.
rust_unexported_symbols += \
	mask_irq \
	mask_ack_irq \
	unmask_irq \
	unmask_threaded_irq \
	irq_activate \
	irq_activate_and_startup \
	irq_startup \
	irq_startup_managed \
	irq_disable \
	irq_shutdown \
	irq_shutdown_and_deactivate \
	irq_percpu_enable \
	irq_percpu_disable \
	rust_irq_chip_test_reset \
	rust_irq_chip_test_mask \
	rust_irq_chip_test_mask_ack \
	rust_irq_chip_test_unmask \
	rust_irq_chip_test_unmask_threaded \
	rust_irq_chip_test_startup \
	rust_irq_chip_test_startup_managed \
	rust_irq_chip_test_activate \
	rust_irq_chip_test_activate_and_startup \
	rust_irq_chip_test_disable \
	rust_irq_chip_test_shutdown \
	rust_irq_chip_test_shutdown_and_deactivate \
	rust_irq_chip_test_percpu_enable \
	rust_irq_chip_test_percpu_disable

# Preserve the ordinary export classes of native IRQ enable/disable entries.
rust_non_gpl_exports += \
	disable_irq_nosync \
	disable_irq \
	enable_irq

# Preserve the module-restricted GPL metadata of native hard-IRQ disable.
rust_c_gpl_exports += \
	disable_hardirq

# Keep locked, NMI, and KUnit IRQ enable/disable entries internal.
rust_unexported_symbols += \
	__disable_irq \
	__enable_irq \
	disable_nmi_nosync \
	enable_nmi \
	rust_irq_enable_test_reset \
	rust_irq_enable_test_disable_nosync \
	rust_irq_enable_test_disable \
	rust_irq_enable_test_enable \
	rust_irq_enable_test_nmi_nosync \
	rust_irq_enable_test_nmi \
	rust_irq_enable_test_locked_disable \
	rust_irq_enable_test_locked_enable \
	rust_irq_enable_test_fail_next

# Keep generic IRQ move completion and KUnit entries internal.
rust_unexported_symbols += \
	irq_fixup_move_pending \
	irq_force_complete_move \
	irq_move_masked_irq \
	__irq_move_irq \
	irq_can_move_in_process_context \
	rust_irq_move_test_reset \
	rust_irq_move_test_fixup \
	rust_irq_move_test_masked \
	rust_irq_move_test_active \
	rust_irq_move_test_can_move \
	rust_irq_move_test_force_complete \
	rust_irq_move_test_fail_next

# Preserve the ordinary export classes of native RCU work entries.
rust_non_gpl_exports += \
	queue_rcu_work \
	flush_rcu_work

# Keep the native RCU callback handoff and KUnit controls internal.
rust_unexported_symbols += \
	rcu_work_rcufn \
	rust_rcu_work_test_reset \
	rust_rcu_work_test_count \
	rust_rcu_work_test_failure_count \
	rust_rcu_work_test_fail_next

# Preserve the ordinary export classes of native scheduler autogroup entries.
rust_non_gpl_exports += \
	sched_autogroup_create_attach \
	sched_autogroup_detach

# Keep the remaining scheduler autogroup entries and KUnit controls internal.
rust_unexported_symbols += \
	autogroup_init \
	autogroup_free \
	task_wants_autogroup \
	autogroup_task_group \
	sched_autogroup_exit_task \
	sched_autogroup_fork \
	sched_autogroup_exit \
	setup_autogroup \
	proc_sched_autogroup_show_task \
	proc_sched_autogroup_set_nice \
	autogroup_path \
	rust_sched_autogroup_test_reset \
	rust_sched_autogroup_test_count \
	rust_sched_autogroup_test_failure_count \
	rust_sched_autogroup_test_fail_next \
	rust_sched_autogroup_test_initialized

# Preserve the ordinary export class of native scheduler priority changes.
rust_non_gpl_exports += \
	set_user_nice

# Keep the remaining scheduler priority-change entries internal.
rust_unexported_symbols += \
	set_load_weight \
	sched_change_begin \
	sched_change_end \
	rust_sched_priority_test_reset \
	rust_sched_priority_test_count \
	rust_sched_priority_test_failure_count \
	rust_sched_priority_test_fail_next \
	rust_sched_priority_test_last_transition

# The C EXPORT_SYMBOL_GPL record remains the sole metadata for the public
# scheduler affinity-change entry.
rust_c_gpl_exports += \
	set_cpus_allowed_ptr

# Keep the remaining scheduler affinity-change entries, helpers, and KUnit
# controls internal.
rust_unexported_symbols += \
	__set_cpus_allowed_ptr \
	__set_cpus_allowed_ptr_locked \
	set_cpus_allowed_common \
	rust_sched_affinity_test_reset \
	rust_sched_affinity_test_count \
	rust_sched_affinity_test_failure_count \
	rust_sched_affinity_test_fail_next \
	rust_sched_affinity_test_last_plan

# Keep the scheduler proxy-execution production entry and KUnit controls
# internal.
rust_unexported_symbols += \
	find_proxy_task \
	rust_sched_proxy_test_reset \
	rust_sched_proxy_test_count \
	rust_sched_proxy_test_failure_count \
	rust_sched_proxy_test_fail_next \
	rust_sched_proxy_test_last_plan \
	rust_sched_proxy_test_ownerless_plan \
	rust_sched_proxy_test_edge_plan

# Keep the scheduler wait-statistics production entries and KUnit controls
# internal.
rust_unexported_symbols += \
	__update_stats_wait_start \
	__update_stats_wait_end \
	__update_stats_enqueue_sleeper \
	rust_sched_wait_stats_test_reset \
	rust_sched_wait_stats_test_count \
	rust_sched_wait_stats_test_failure_count \
	rust_sched_wait_stats_test_fail_next \
	rust_sched_wait_stats_test_last_stage \
	rust_sched_wait_stats_test_should_fail \
	rust_sched_wait_stats_test_last_failure

# Keep the scheduler RT and RR sysctl callbacks and KUnit controls internal.
rust_unexported_symbols += \
	sched_rt_handler \
	sched_rr_handler \
	rust_sched_rt_sysctl_test_reset \
	rust_sched_rt_sysctl_test_count \
	rust_sched_rt_sysctl_test_failure_count \
	rust_sched_rt_sysctl_test_fail_next \
	rust_sched_rt_sysctl_test_last_stage \
	rust_sched_rt_sysctl_test_should_fail \
	rust_sched_rt_sysctl_test_last_failure

# Keep anonymous-VMA lifecycle entries and KUnit controls internal.
rust_unexported_symbols += \
	find_mergeable_anon_vma \
	__anon_vma_prepare \
	anon_vma_clone \
	anon_vma_fork \
	unlink_anon_vmas \
	rust_anon_vma_state_test_reset \
	rust_anon_vma_state_test_count \
	rust_anon_vma_state_test_failure_count \
	rust_anon_vma_state_test_fail_next \
	rust_anon_vma_state_test_last_stage \
	rust_anon_vma_state_test_last_failure

# Keep the native scheduler NOHZ CPU wake entry and KUnit controls internal.
rust_unexported_symbols += \
	wake_up_nohz_cpu \
	rust_sched_wake_nohz_cpu_test_reset \
	rust_sched_wake_nohz_cpu_test_count \
	rust_sched_wake_nohz_cpu_test_failure_count \
	rust_sched_wake_nohz_cpu_test_fail_next \
	rust_sched_wake_nohz_cpu_test_run

# Public dynamic POSIX clock lifecycle exports retain their C GPL metadata.
rust_c_gpl_exports += \
	posix_clock_register \
	posix_clock_unregister

# Keep dynamic POSIX clock callbacks and KUnit controls internal.
rust_unexported_symbols += \
	posix_clock_read \
	posix_clock_poll \
	posix_clock_ioctl \
	posix_clock_open \
	posix_clock_release \
	pc_clock_adjtime \
	pc_clock_gettime \
	pc_clock_getres \
	pc_clock_settime \
	rust_posix_clock_state_test_reset \
	rust_posix_clock_state_test_count \
	rust_posix_clock_state_test_failure_count \
	rust_posix_clock_state_test_fail_next

# The tick-device broadcast control retains its C GPL export metadata.
rust_c_gpl_exports += \
	tick_broadcast_oneshot_control

# Keep the remaining tick-device entries and KUnit controls internal.
rust_unexported_symbols += \
	tick_get_device \
	tick_is_oneshot_available \
	tick_handle_periodic \
	tick_setup_periodic \
	tick_install_replacement \
	tick_check_replacement \
	tick_check_new_device \
	tick_cpu_dying \
	tick_shutdown \
	tick_suspend_local \
	tick_resume_local \
	tick_suspend \
	tick_resume \
	tick_freeze \
	tick_unfreeze \
	tick_program_event \
	tick_resume_oneshot \
	tick_setup_oneshot \
	tick_switch_to_oneshot \
	tick_oneshot_mode_active \
	tick_init_highres \
	rust_tick_device_state_test_reset \
	rust_tick_device_state_test_fail_next \
	rust_tick_device_state_test_failure_count \
	rust_tick_device_state_test_count

# Keep all ntp-frequency entries and KUnit controls internal.
rust_unexported_symbols += \
	ntp_clear \
	ntp_tick_length \
	ntp_get_skew_delta \
	ntp_drain_skew \
	ntp_get_next_leap \
	second_overflow \
	ntp_notify_cmos_timer \
	ntp_adjtimex \
	ntp_init \
	ntp_tick_adj_setup \
	sync_hw_clock \
	sync_timer_callback \
	rust_ntp_frequency_state_test_reset \
	rust_ntp_frequency_state_test_fail_next \
	rust_ntp_frequency_state_test_failure_count \
	rust_ntp_frequency_state_test_count

# Keep the existing GPL export metadata for time namespace conversion.
rust_c_gpl_exports += \
	do_timens_ktime_to_host

# Keep the remaining time namespace entries and KUnit controls internal.
rust_unexported_symbols += \
	copy_time_ns \
	free_time_ns \
	timens_on_fork \
	proc_timens_show_offsets \
	proc_timens_set_offset \
	timens_get \
	timens_for_children_get \
	timens_put \
	timens_install \
	timens_owner \
	time_ns_init \
	rust_time_namespace_state_test_reset \
	rust_time_namespace_state_test_fail_next \
	rust_time_namespace_state_test_failure_count \
	rust_time_namespace_state_test_count

# Keep clocksource suspend entries and KUnit controls internal.
rust_unexported_symbols += \
	clocksource_is_suspend \
	__clocksource_suspend_select \
	clocksource_suspend_select \
	clocksource_start_suspend_timing \
	clocksource_stop_suspend_timing \
	clocksource_suspend \
	clocksource_resume \
	rust_clocksource_suspend_state_test_reset \
	rust_clocksource_suspend_state_test_fail_next \
	rust_clocksource_suspend_state_test_failure_count \
	rust_clocksource_suspend_state_test_count

# Preserve the GPL-only export classes of the Rust-defined timecounter entries.
rust_c_gpl_exports += \
	timecounter_init \
	timecounter_read

# Keep the internal timecounter state entry and KUnit controls unexported.
rust_unexported_symbols += \
	timecounter_read_delta \
	rust_timecounter_state_test_reset \
	rust_timecounter_state_test_fail_next \
	rust_timecounter_state_test_failure_count \
	rust_timecounter_state_test_count

rust_exports = $(NM) -p --defined-only $(1) | awk '$$2~/(T|R|D|B)/ && $$3!~/__(pfx|cfi|odr_asan)/ { printf $(2),$$3 }'
rust_auto_export_skip := $(rust_non_gpl_exports) $(rust_c_gpl_exports) \
	$(rust_unexported_symbols)
rust_gpl_exports = $(NM) -p --defined-only $(1) | awk -v skip='$(rust_auto_export_skip)' 'BEGIN { count = split(skip, symbols); for (i = 1; i <= count; i++) skipped[symbols[i]] = 1 } $$2~/(T|R|D|B)/ && $$3!~/__(pfx|cfi|odr_asan)/ && !($$3 in skipped) { printf $(2),$$3 }'

quiet_cmd_exports = EXPORTS $@
      cmd_exports = \
	$(call rust_gpl_exports,$<,"EXPORT_SYMBOL_RUST_GPL(%s);\n") > $@

$(obj)/exports_core_generated.h: $(obj)/core.o FORCE
	$(call if_changed,exports)

# Even though Rust kernel modules should never use the bindings directly,
# symbols from the `bindings` crate and the C helpers need to be exported
# because Rust generics and inlined functions may not get their code generated
# in the crate where they are defined. Other helpers, called from non-inline
# functions, may not be exported, in principle. However, in general, the Rust
# compiler does not guarantee codegen will be performed for a non-inline
# function either. Therefore, we export all symbols from helpers and bindings.
# In the future, this may be revisited to reduce the number of exports after
# the compiler is informed about the places codegen is required.
$(obj)/exports_helpers_generated.h: $(obj)/helpers/helpers.o FORCE
	$(call if_changed,exports)

$(obj)/exports_bindings_generated.h: $(obj)/bindings.o FORCE
	$(call if_changed,exports)

$(obj)/exports_kernel_generated.h: $(obj)/kernel.o FORCE
	$(call if_changed,exports)

quiet_cmd_rustc_procmacrolibrary = $(if $(skip_clippy),RUSTC,$(RUSTC_OR_CLIPPY_QUIET)) PL $@
      cmd_rustc_procmacrolibrary = \
	$(rustc_target_envs) \
	$(if $(skip_clippy),$(RUSTC),$(RUSTC_OR_CLIPPY)) \
		$(filter-out $(skip_flags),$(rust_common_flags) $(rustc_target_flags)) \
		--emit=dep-info=$(depfile) --emit=link=$@ --crate-type rlib -O \
		--out-dir $(objtree)/$(obj)/host -L$(objtree)/$(obj)/host \
		--crate-name $(patsubst lib%.rlib,%,$(notdir $@)) $<

$(obj)/host/libproc_macro2.rlib: private skip_clippy = 1
$(obj)/host/libproc_macro2.rlib: private rustc_target_flags = $(proc_macro2-flags)
$(obj)/host/libproc_macro2.rlib: $(src)/proc-macro2/lib.rs FORCE
	+$(call if_changed_dep,rustc_procmacrolibrary)

$(obj)/host/libquote.rlib: private skip_clippy = 1
$(obj)/host/libquote.rlib: private skip_flags = $(quote-skip_flags)
$(obj)/host/libquote.rlib: private rustc_target_flags = $(quote-flags)
$(obj)/host/libquote.rlib: $(src)/quote/lib.rs $(obj)/host/libproc_macro2.rlib FORCE
	+$(call if_changed_dep,rustc_procmacrolibrary)

$(obj)/host/libsyn.rlib: private skip_clippy = 1
$(obj)/host/libsyn.rlib: private rustc_target_flags = $(syn-flags)
$(obj)/host/libsyn.rlib: $(src)/syn/lib.rs $(obj)/host/libquote.rlib FORCE
	+$(call if_changed_dep,rustc_procmacrolibrary)

quiet_cmd_rustc_procmacro = $(if $(skip_clippy),RUSTC,$(RUSTC_OR_CLIPPY_QUIET)) P $@
      cmd_rustc_procmacro = \
	$(rustc_target_envs) \
	$(if $(skip_clippy),$(RUSTC),$(RUSTC_OR_CLIPPY)) $(rust_common_flags) $(rustc_target_flags) \
		-Clinker-flavor=gcc -Clinker=$(HOSTCC) \
		-Clink-args='$(call escsq,$(KBUILD_PROCMACROLDFLAGS))' \
		--emit=dep-info=$(depfile) --emit=link=$@ --extern proc_macro \
		--crate-type proc-macro -L$(objtree)/$(obj)/host \
		--crate-name $(patsubst lib%.$(procmacro-extension),%,$(notdir $@)) \
		@$(objtree)/include/generated/rustc_cfg $<

# Procedural macros can only be used with the `rustc` that compiled it.
$(obj)/$(libzerocopy_derive_name): private skip_clippy = 1
$(obj)/$(libzerocopy_derive_name): private rustc_target_flags = $(zerocopy_derive-flags)
$(obj)/$(libzerocopy_derive_name): $(src)/zerocopy-derive/lib.rs $(obj)/host/libproc_macro2.rlib \
    $(obj)/host/libquote.rlib $(obj)/host/libsyn.rlib FORCE
	+$(call if_changed_dep,rustc_procmacro)

$(obj)/$(libmacros_name): private rustc_target_flags = \
    --extern proc_macro2 --extern quote --extern syn
$(obj)/$(libmacros_name): $(src)/macros/lib.rs $(obj)/host/libproc_macro2.rlib \
    $(obj)/host/libquote.rlib $(obj)/host/libsyn.rlib FORCE
	+$(call if_changed_dep,rustc_procmacro)

$(obj)/$(libpin_init_internal_name): private rustc_target_flags = $(pin_init_internal-flags)
$(obj)/$(libpin_init_internal_name): $(src)/pin-init/internal/src/lib.rs \
    $(obj)/host/libproc_macro2.rlib $(obj)/host/libquote.rlib $(obj)/host/libsyn.rlib FORCE
	+$(call if_changed_dep,rustc_procmacro)

# `rustc` requires `-Zunstable-options` to use custom target specifications
# since Rust 1.95.0 (https://github.com/rust-lang/rust/pull/151534).
quiet_cmd_rustc_library = $(if $(skip_clippy),RUSTC,$(RUSTC_OR_CLIPPY_QUIET)) L $@
      cmd_rustc_library = \
	$(rustc_target_envs) \
	OBJTREE=$(abspath $(objtree)) \
	$(if $(skip_clippy),$(RUSTC),$(RUSTC_OR_CLIPPY)) \
		$(filter-out $(skip_flags),$(rust_flags)) $(rustc_target_flags) \
		--emit=dep-info=$(depfile) --emit=$(if $(link_helper),llvm-bc=$(patsubst %.o,%.bc,$@),obj=$@) \
		--emit=metadata=$(dir $@)$(patsubst %.o,lib%.rmeta,$(notdir $@)) \
		--crate-type rlib -L$(objtree)/$(obj) \
		--crate-name $(patsubst %.o,%,$(notdir $@)) $< \
		--sysroot=/dev/null \
		-Zunstable-options \
	$(if $(link_helper),;$(LLVM_LINK) --internalize --suppress-warnings $(patsubst %.o,%.bc,$@) \
		$(obj)/helpers/helpers$(if $(part-of-module),_module).bc -o $(patsubst %.o,%.m.bc,$@); \
		$(CC) $(CLANG_FLAGS) $(filter-out $(CC_FLAGS_LTO),$(KBUILD_CFLAGS)) \
		$(CC_FLAGS_RUST_INLINE_HELPERS) -Wno-override-module -c $(patsubst %.o,%.m.bc,$@) -o $@ \
		$(cmd_ld_single)) \
	$(if $(rustc_objcopy),;$(OBJCOPY) $(rustc_objcopy) $@) \
	$(cmd_objtool)

rust-analyzer:
	$(Q)MAKEFLAGS= $(srctree)/scripts/generate_rust_analyzer.py \
		--cfgs='core=$(core-cfgs)' $(core-edition) \
		--cfgs='zerocopy=$(zerocopy-cfgs)' \
		--cfgs='proc_macro2=$(proc_macro2-cfgs)' \
		--cfgs='quote=$(quote-cfgs)' \
		--cfgs='syn=$(syn-cfgs)' \
		--cfgs='zerocopy_derive=$(zerocopy_derive-cfgs)' \
		--cfgs='pin_init_internal=$(pin_init_internal-cfgs)' \
		--cfgs='pin_init=$(pin_init-cfgs)' \
		--envs='zerocopy=$(zerocopy-envs)' \
		$(realpath $(srctree)) $(realpath $(objtree)) \
		$(rustc_sysroot) $(RUST_LIB_SRC) $(if $(KBUILD_EXTMOD),$(srcroot)) \
		> rust-project.json

redirect-intrinsics = \
	__addsf3 __eqsf2 __extendsfdf2 __gesf2 __lesf2 __ltsf2 __mulsf3 __nesf2 __truncdfsf2 __unordsf2 \
	__adddf3 __eqdf2 __ledf2 __ltdf2 __muldf3 __unorddf2 \
	__muloti4 __multi3 \
	__udivmodti4 __udivti3 __umodti3

ifdef CONFIG_ARM
	# Add eabi initrinsics for ARM 32-bit
	redirect-intrinsics += \
		__aeabi_fadd __aeabi_fmul __aeabi_fcmpeq __aeabi_fcmple __aeabi_fcmplt __aeabi_fcmpun \
		__aeabi_dadd __aeabi_dmul __aeabi_dcmple __aeabi_dcmplt __aeabi_dcmpun \
		__aeabi_uldivmod
endif
ifneq ($(or $(CONFIG_ARM64),$(and $(CONFIG_RISCV),$(CONFIG_64BIT))),)
	# These intrinsics are defined for ARM64 and RISCV64
	redirect-intrinsics += \
		__ashrti3 \
		__ashlti3 __lshrti3
endif
ifdef CONFIG_PPC32
	redirect-intrinsics += \
		__udivdi3 __umoddi3
endif

ifdef CONFIG_MODVERSIONS
cmd_gendwarfksyms = $(if $(skip_gendwarfksyms),, \
	$(call rust_exports,$@,"%s\n") | \
	scripts/gendwarfksyms/gendwarfksyms \
		$(if $(KBUILD_GENDWARFKSYMS_STABLE), --stable) \
		$(if $(KBUILD_SYMTYPES), --symtypes $(@:.o=.symtypes),) \
		$@ >> $(dot-target).cmd)
endif

define rule_rustc_library
	$(call cmd_and_fixdep,rustc_library)
	$(call cmd,gen_objtooldep)
	$(call cmd,gendwarfksyms)
endef

define rule_rust_cc_library
	$(call if_changed_rule,cc_o_c)
	$(call cmd,force_checksrc)
	$(call cmd,gendwarfksyms)
endef

# helpers.o uses the same export mechanism as Rust libraries, so ensure symbol
# versions are calculated for the helpers too.
$(obj)/helpers/helpers.o: $(src)/helpers/helpers.c $(recordmcount_source) FORCE
	+$(call if_changed_rule,rust_cc_library)

# Disable symbol versioning for exports.o to avoid conflicts with the actual
# symbol versions generated from Rust objects.
$(obj)/exports.o: private skip_gendwarfksyms = 1

$(obj)/core.o: private skip_clippy = 1
$(obj)/core.o: private skip_flags = $(core-skip_flags)
$(obj)/core.o: private rustc_objcopy = $(foreach sym,$(redirect-intrinsics),--redefine-sym $(sym)=__rust$(sym))
$(obj)/core.o: private rustc_target_flags = $(core-flags)
$(obj)/core.o: $(RUST_LIB_SRC)/core/src/lib.rs \
    $(wildcard $(objtree)/include/config/RUSTC_VERSION_TEXT) FORCE
	+$(call if_changed_rule,rustc_library)
ifneq ($(or $(CONFIG_X86_64),$(CONFIG_X86_32)),)
$(obj)/core.o: scripts/target.json
endif
KCOV_INSTRUMENT_core.o := n

$(obj)/compiler_builtins.o: private skip_gendwarfksyms = 1
$(obj)/compiler_builtins.o: private rustc_objcopy = -w -W '__*'
$(obj)/compiler_builtins.o: $(src)/compiler_builtins.rs $(obj)/core.o FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/zerocopy.o: private skip_clippy = 1
$(obj)/zerocopy.o: private skip_gendwarfksyms = 1
$(obj)/zerocopy.o: private rustc_target_envs := $(zerocopy-envs)
$(obj)/zerocopy.o: private rustc_target_flags = $(zerocopy-flags)
$(obj)/zerocopy.o: $(src)/zerocopy/src/lib.rs $(obj)/compiler_builtins.o FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/pin_init.o: private skip_gendwarfksyms = 1
$(obj)/pin_init.o: private rustc_target_flags = $(pin_init-flags)
$(obj)/pin_init.o: $(src)/pin-init/src/lib.rs $(obj)/compiler_builtins.o \
    $(obj)/$(libpin_init_internal_name) $(obj)/$(libmacros_name) FORCE
	+$(call if_changed_rule,rustc_library)

# Even if normally `build_error` is not a kernel object, it should still be
# treated as such so that we pass the same flags. Otherwise, for instance,
# `rustc` will complain about missing sanitizer flags causing an ABI mismatch.
$(obj)/build_error.o: private is-kernel-object := y
$(obj)/build_error.o: private skip_gendwarfksyms = 1
$(obj)/build_error.o: $(src)/build_error.rs $(obj)/compiler_builtins.o FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/ffi.o: private skip_gendwarfksyms = 1
$(obj)/ffi.o: $(src)/ffi.rs $(obj)/compiler_builtins.o FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/bindings.o: private rustc_target_flags = --extern ffi --extern pin_init
$(obj)/bindings.o: $(src)/bindings/lib.rs \
    $(obj)/ffi.o \
    $(obj)/pin_init.o \
    $(obj)/bindings/bindings_generated.rs \
    $(obj)/bindings/bindings_helpers_generated.rs FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/uapi.o: private rustc_target_flags = --extern ffi --extern pin_init
$(obj)/uapi.o: private skip_gendwarfksyms = 1
$(obj)/uapi.o: $(src)/uapi/lib.rs \
    $(obj)/ffi.o \
    $(obj)/pin_init.o \
    $(obj)/uapi/uapi_generated.rs FORCE
	+$(call if_changed_rule,rustc_library)

$(obj)/kernel.o: private rustc_target_flags = --extern ffi --extern pin_init \
    --extern build_error --extern macros --extern bindings --extern uapi \
    --extern zerocopy --extern zerocopy_derive
$(obj)/kernel.o: $(src)/kernel/lib.rs $(obj)/build_error.o $(obj)/pin_init.o \
    $(obj)/$(libmacros_name) $(obj)/bindings.o $(obj)/uapi.o \
    $(obj)/zerocopy.o $(obj)/$(libzerocopy_derive_name) FORCE
	+$(call if_changed_rule,rustc_library)

# Rust has no per-function notrace marker. Compile the NMI-safe readers
# without patchable function entries to retain that contract.
$(obj)/timekeeping_fast_read_state.o: private skip_gendwarfksyms = 1
$(obj)/timekeeping_fast_read_state.o: private rustc_target_flags = \
    --extern ffi --extern pin_init --extern bindings \
    -Zpatchable-function-entry=0
$(obj)/timekeeping_fast_read_state.o: $(src)/timekeeping_fast_read_state.rs \
    $(obj)/bindings.o $(obj)/pin_init.o $(obj)/ffi.o FORCE
	+$(call if_changed_rule,rustc_library)

ifdef CONFIG_JUMP_LABEL
$(obj)/kernel.o: $(obj)/kernel/generated_arch_static_branch_asm.rs
endif
ifndef CONFIG_UML
ifdef CONFIG_BUG
$(obj)/kernel.o: $(obj)/kernel/generated_arch_warn_asm.rs $(obj)/kernel/generated_arch_reachable_asm.rs
endif
endif

ifdef CONFIG_RUST_INLINE_HELPERS
$(obj)/kernel.o: private link_helper = 1
$(obj)/kernel.o: $(obj)/helpers/helpers.bc
endif

endif # CONFIG_RUST
