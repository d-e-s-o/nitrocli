# Makefile

# Copyright (C) 2017-2026 The Nitrocli Developers
# SPDX-License-Identifier: GPL-3.0-or-later

SHELL := bash

PS2PDF ?= ps2pdf
GROFF ?= groff

NITROCLI_MAN := doc/nitrocli.1
NITROCLI_PDF := $(addsuffix .pdf,$(NITROCLI_MAN))

.PHONY: doc
doc: $(NITROCLI_PDF)

# We assume and do not check existence of man, which, false, and echo
# commands.
$(NITROCLI_PDF): $(NITROCLI_MAN)
	@if which $(PS2PDF) &> /dev/null; then \
		man --local-file --troff $(<) | $(PS2PDF) - $(@); \
	elif which $(GROFF) &> /dev/null; then \
		$(GROFF) -T pdf -man $(<) > $(@); \
	else \
		(echo "$(PS2PDF) and $(GROFF) command not found, unable to generate documentation"; false); \
	fi
