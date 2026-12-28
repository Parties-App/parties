#!/bin/sh
# After the .rpm was removed ($1 is 0) or upgraded: the folder of its licences
# belongs to no package, so rpm leaves it.
if [ "$1" = 0 ]; then
    rmdir /usr/share/licenses/parties 2> /dev/null || :
fi
