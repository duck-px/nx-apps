# Builds one Duck Shop app: apps/<id>/src/*.c -> build/<platform>/<id>.elf
# scripts/build_native.sh copies this file next to the sources, inside the firmware's
# workspace/all/shop-<id>, and runs it in the device's toolchain.
ifeq (,$(PLATFORM))
$(error please specify PLATFORM)
endif
ifeq (,$(CROSS_COMPILE))
$(error missing CROSS_COMPILE for this toolchain)
endif
ifeq (,$(TARGET))
$(error please specify TARGET, the app id)
endif
include ../../$(PLATFORM)/platform/Makefile.env
SDL ?= SDL
INCDIR = -I. -I../common/ -I../include -I../../$(PLATFORM)/platform/
include ../common/ui/ui.mk
SOURCE = $(sort $(wildcard *.c)) \
         ../common/utils.c ../common/api.c ../common/text_shape.c ../common/i18n.c ../common/audio_manager.c \
         ../common/config.c ../common/scaler.c ../common/wifi.c \
         ../common/wget_fetch.c $(UI_COMPONENT_SRCS) $(UI_DIR)/ui_list.c \
         ../../$(PLATFORM)/platform/platform.c

CC = $(CROSS_COMPILE)gcc
PREPARE =
# the fixed seed and -s keep the program identical from build to build, so an unchanged
# app keeps its checksum and is not offered as an update every day
CFLAGS  += $(OPT) -frandom-seed=$(TARGET)
CFLAGS  += $(INCDIR) -I../../$(PLATFORM)/libmsettings -DPLATFORM=\"$(PLATFORM)\" -std=gnu99
LDFLAGS += -L../../$(PLATFORM)/libmsettings -lmsettings -lSDL2_image -lSDL2_ttf -lm -ldl -lz -lpthread -s
PRODUCT = build/$(PLATFORM)/$(TARGET).elf

.PHONY: all
all: program

# an app that needs more of the firmware's code lists it in its src/extra.mk:
# SOURCE += files, LDFLAGS += libraries, PREPARE += targets to run first
-include extra.mk

.PHONY: program
program: $(PREPARE)
	mkdir -p build/$(PLATFORM)
	$(CC) $(SOURCE) -o $(PRODUCT) $(CFLAGS) $(LDFLAGS)
