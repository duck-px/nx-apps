# The player's screen only. The part that plays (musicplayerd) stays in the firmware: the quick
# menu and Audiobooks use it too, and it is what decodes chiptunes, so libgme is not needed here.
include Makefile

.PHONY: shop
shop:
	mkdir -p build/$(PLATFORM) $(OPUS_OBJ_DIR)
	$(CC) -c $(OPUS_ALL_SRC) $(OPUS_CFLAGS) $(OPUS_INCDIR)
	mv *.o $(OPUS_OBJ_DIR)/
	$(CC) $(SOURCE) $(OPUS_OBJ_DIR)/*.o -o $(PRODUCT) $(MY_CFLAGS) -DHAVE_GME $(MY_LDFLAGS) -Wl,--gc-sections
