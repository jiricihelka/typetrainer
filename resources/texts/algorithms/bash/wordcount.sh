#!/bin/sh
# wordcount.sh -- rank the words on standard input by frequency.
#
# Lower-case the text, break it into one word per line, tally each
# word with sort and uniq, then order by count and keep the winners.
# Words of one or two characters are dropped as noise.
#
# Usage: wordcount.sh [count] < text   (count defaults to 10)

set -eu

count=${1:-10}

tr '[:upper:]' '[:lower:]' \
  | tr -cs '[:alnum:]' '\n' \
  | awk 'length($0) > 2' \
  | sort \
  | uniq -c \
  | sort -rn \
  | head -n "$count"
