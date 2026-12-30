#!/bin/sh
# Applies what the DHCP server handed out.
case "$1" in
deconfig)
  ip addr flush dev "$interface"
  ;;
bound|renew)
  ip addr replace "$ip/${mask:-24}" brd + dev "$interface"
  for r in $router; do ip route replace default via "$r" dev "$interface"; break; done
  : > /run/resolv.new
  for d in $dns; do echo "nameserver $d" >> /run/resolv.new; done
  mv /run/resolv.new /run/resolv.conf
  ;;
esac
