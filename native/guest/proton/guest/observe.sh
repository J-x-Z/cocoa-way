# Unprivileged, post-wait only. Input is confined to the current ephemeral test.
link_file() {
    [[ -f $1 && ! -L $1 && -O $1 && $(realpath -e -- "$1") == "$1" &&
       $(stat -c %h -- "$1") == 1 && $(stat -c %s -- "$1") -le $2 ]]
}
link_context() {
    [[ $EUID == 65534 && -O $state && ! -L $state &&
       ( ( $state =~ ^/tmp/g2-proton\.[A-Za-z0-9]{8}$ && $1 == "$state/kit/app" ) ||
         ( $state =~ ^/tmp/cwpe\.[A-Za-z0-9]{10}$ && $1 == "$state/app" ) ) &&
       -d $1 && -O $1 && ! -L $1 && $(realpath -e -- "$1") == "$1" ]]
}
