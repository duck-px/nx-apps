# firmware code this app needs besides the common part (see scripts/native/app.mk)
WEBP = ../minarch/libretro-common
INCDIR += -I$(WEBP)/include
SOURCE += ../nextui/menulogo.c ../common/image_load.c $(WEBP)/formats/webp/rwebp.c $(WEBP)/formats/vp8/rvp8.c
LDFLAGS += -lgametimedb -lsqlite3
PREPARE += gametime-db gametime-webp

.PHONY: gametime-db gametime-webp
gametime-db:
	make -C ../libgametimedb TARGET=gametimedb
gametime-webp:
	[ -d $(WEBP) ] || make -C ../minarch libretro-common
include caps/caps.mk
