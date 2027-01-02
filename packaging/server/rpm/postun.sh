# The data stays in /var/lib/parties: rpm knows no request to delete it.
# $1 is the number of versions that are left. The folders of the plugins that
# came with the server are in no list of the package, so rpm leaves them.
if [ "$1" = 0 ]; then
    rmdir /usr/share/parties-server/plugins /usr/share/parties-server 2> /dev/null || :
fi
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi
