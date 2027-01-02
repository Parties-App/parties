# The data stays in /var/lib/parties: rpm knows no request to delete it.
# The folders of the plugins that came with the server are in no list of the
# package, so rpm leaves them. This runs after an upgrade too, for the version
# that is there now may be an older one without plugins. A folder with anything
# in it stays.
rmdir /usr/share/parties-server/plugins /usr/share/parties-server 2> /dev/null || :
if [ -d /run/systemd/system ]; then
    systemctl daemon-reload || :
fi
