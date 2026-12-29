# In the firmware's build the emulator is built first and brings these headers.
include Makefile

.PHONY: shop
shop:
	[ -d ../minarch/libretro-common ] || $(MAKE) -C ../minarch libretro-common
	$(MAKE) all
