TARGET = me-lab
OBJS = probe.o boot.o
VPATH = $(LAB)/samples:$(LAB)/psp-me-sys
CFLAGS = -O2 -G0 -Wall -Wextra -Werror -ffp-contract=off -fno-strict-aliasing -I$(LAB)/psp-me-sys
ASFLAGS = -G0
BUILD_PRX = 1
PSPSDK := $(shell psp-config --pspsdk-path)
include $(PSPSDK)/lib/build.mak
