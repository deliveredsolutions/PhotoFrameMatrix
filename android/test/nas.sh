#!/bin/sh
# Starts a throwaway Samba server on this machine: nas.sh FOLDER PROTOCOL (SMB2_02, SMB2_10, SMB3_00 or SMB3). Needs root.
D=$1; W=/tmp/pf-smb; pkill -9 smbd; sleep 0.3; mkdir -p $W $D/landscape $D/portrait; chmod -R 777 $D
cat > $W/smb.conf <<C
[global]
 server role = standalone server
 map to guest = Bad User
 server min protocol = SMB2_02
 server max protocol = $2
 server signing = ${3:-auto}
 private dir = $W
 lock directory = $W
 state directory = $W
 cache directory = $W
 pid directory = $W
 ncalrpc dir = $W/nc
 log file = $W/log
 smb ports = 445
 passdb backend = tdbsam:$W/pass.tdb
[photoframe]
 path = $D
 read only = yes
 write list = phone
 force create mode = 0666
C
for u in "phone:schön geheim" "frames:read only"; do n=${u%%:*}; p=${u#*:}; id $n >/dev/null 2>&1 || useradd -M $n; printf '%s\n%s\n' "$p" "$p" | smbpasswd -c $W/smb.conf -s -a $n >/dev/null; done
smbd -D -s $W/smb.conf
