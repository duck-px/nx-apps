# Links host.c with a Rust app (lib<APP>.a) into <APP>.elf for the device. Runs inside the firmware's toolchain:
#   make APPS="files photos"
# NX: the firmware's workspace, or what is needed of it (../vendor/fw); RUST: the .a files; RC, CHDR: rcheevos and the
# headers of libchdr
HERE := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
NX ?= $(HERE)../vendor/fw
RC ?= $(HERE)../vendor/rcheevos
CHDR ?= $(HERE)../vendor/libchdr
RUST ?= $(HERE)../target/aarch64-unknown-linux-gnu/release
OUT ?= $(HERE)../out
ifeq (,$(CROSS_COMPILE))
$(error missing CROSS_COMPILE for this toolchain)
endif
PLATFORM ?= tg5040
ALL = $(NX)/all
PLAT = $(NX)/$(PLATFORM)
include $(PLAT)/platform/Makefile.env
UI_DIR = $(ALL)/common/ui
include $(UI_DIR)/ui.mk
SOURCE = host.c $(addprefix $(ALL)/common/,utils.c api.c text_shape.c i18n.c audio_manager.c config.c scaler.c wifi.c display_helper.c) $(ALL)/mediaplayer/ffplay_engine.c \
         $(UI_COMPONENT_SRCS) $(UI_DIR)/ui_list.c $(UI_DIR)/ui_keyboard.c $(PLAT)/platform/platform.c
CC = $(CROSS_COMPILE)gcc
# the seed and no build id: the same sources give the same file, so the shop sees no false update
CFLAGS += $(OPT) -std=gnu99 -DPLATFORM=\"$(PLATFORM)\" -I. -I$(ALL)/common -I$(ALL)/include -I$(ALL)/mediaplayer -I$(PLAT)/platform -I$(PLAT)/libmsettings
LDFLAGS += -L$(OUT) -lmsettings -Wl,--unresolved-symbols=ignore-in-shared-libs -Wl,--build-id=none -Wl,--gc-sections -s -Wl,--as-needed -lsqlite3

all: $(addprefix $(OUT)/,$(addsuffix .elf,$(APPS)))

# the device's side is compiled once for all the apps
$(OUT)/host.o: $(SOURCE) Makefile
	mkdir -p $(OUT)
	$(CC) $(filter-out -flto,$(CFLAGS)) -frandom-seed=host -ffunction-sections -fdata-sections -r -nostdlib $(SOURCE) -o $@
# only to link against: on the device the firmware's own library is used
$(OUT)/libmsettings.so: $(PLAT)/libmsettings/msettings.c
	mkdir -p $(OUT)
	$(CC) -shared -fpic $< -o $@ -Wl,-soname,libmsettings.so
# RetroAchievements: the firmware's code for it, rcheevos ($(RC)) and the headers of libchdr ($(CHDR))
RA_SOURCE = ra.c $(addprefix $(ALL)/ratools/,ratools_scan.c ratools_reset.c) $(ALL)/minarch/chd_reader.c $(ALL)/minarch/chd_tracks.c \
         $(addprefix $(ALL)/common/,http.c ra_auth.c ra_offline.c ra_offline_net.c ra_badge_path.c ra_hash_cache.c ra_hash_cdreader.c cjson/cJSON.c) \
         $(RC)/src/rc_compat.c $(RC)/src/rc_util.c $(RC)/src/rc_version.c $(RC)/src/rcheevos/consoleinfo.c $(RC)/src/rcheevos/format.c $(wildcard $(RC)/src/rapi/*.c) \
         $(wildcard $(RC)/src/rhash/*.c)
$(OUT)/ra.o: $(RA_SOURCE) Makefile
	mkdir -p $(OUT)/inc && ln -sfn $(RC)/include $(OUT)/inc/rcheevos
	$(CC) $(filter-out -flto,$(CFLAGS)) -DRC_DISABLE_LUA -DRC_CLIENT_SUPPORTS_HASH -DHAS_CHDR -I$(OUT)/inc -I$(RC)/include -I$(RC)/src -I$(CHDR)/include \
		-I$(ALL)/ratools -I$(ALL)/minarch -frandom-seed=ra -ffunction-sections -fdata-sections -r -nostdlib $(RA_SOURCE) -o $@
# also only to link against
$(OUT)/libchdr.so:
	for f in open close read get_header get_metadata; do echo "void chd_$$f(void) {}"; done > $(OUT)/chdr.c
	$(CC) -shared -fpic $(OUT)/chdr.c -o $@ -Wl,-soname,libchdr.so.0
$(OUT)/retro.elf: $(OUT)/host.o $(OUT)/ra.o $(OUT)/libmsettings.so $(OUT)/libchdr.so $(RUST)/libretro.a
	$(CC) $(OUT)/host.o $(OUT)/ra.o $(RUST)/libretro.a -o $@ $(LDFLAGS) -lzip -lchdr -lz

$(OUT)/%.elf: $(OUT)/host.o $(OUT)/libmsettings.so $(RUST)/lib%.a
	$(CC) $(OUT)/host.o $(RUST)/lib$*.a -o $@ $(LDFLAGS)
