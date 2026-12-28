# The screen of "Аудиокниги" for tg5040. Runs inside the firmware's toolchain image (see ../build.sh),
# which sets CROSS_COMPILE and PREFIX. NX is the part of the firmware's sources the program shares.
ifeq (,$(CROSS_COMPILE))
$(error missing CROSS_COMPILE for this toolchain)
endif
PLATFORM = tg5040
NX = ../../nx/workspace
ALL = $(NX)/all
PLAT = $(NX)/$(PLATFORM)
OUT ?= build

include $(PLAT)/platform/Makefile.env
UI_DIR = $(ALL)/common/ui
include $(UI_DIR)/ui.mk

COMMON = $(addprefix $(ALL)/common/,utils.c api.c text_shape.c i18n.c audio_manager.c config.c scaler.c wifi.c)
SOURCE = main.c deck.c draw.c play.c shelf.c \
         $(ALL)/musicplayer/music_client.c $(ALL)/musicplayer/music_service_client.c \
         $(COMMON) $(UI_COMPONENT_SRCS) $(UI_DIR)/ui_list.c $(PLAT)/platform/platform.c

CC = $(CROSS_COMPILE)gcc
# the seed and no build id: the same sources give the same file, so the shop sees no false update
CFLAGS += $(OPT) -std=gnu99 -DPLATFORM=\"$(PLATFORM)\" -frandom-seed=abook \
          -I. -I$(ALL)/common -I$(ALL)/include -I$(ALL)/musicplayer -I$(PLAT)/platform -I$(PLAT)/libmsettings
LDFLAGS += -L$(OUT) -lmsettings -Wl,--unresolved-symbols=ignore-in-shared-libs -Wl,--build-id=none -s

$(OUT)/abook_ui: $(OUT)/libmsettings.so $(SOURCE) $(wildcard *.h)
	$(CC) $(SOURCE) -o $@ $(CFLAGS) $(LDFLAGS)

# only to link against: on the device the firmware's own library is used
$(OUT)/libmsettings.so: $(PLAT)/libmsettings/msettings.c
	mkdir -p $(OUT)
	$(CC) -shared -fpic $< -o $@ -Wl,-soname,libmsettings.so

clean:
	rm -rf $(OUT)
.PHONY: clean
