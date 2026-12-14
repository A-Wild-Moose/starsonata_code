#!/bin/bash
setcap cap_net_raw,cap_net_admin=eip ./target/$1/shop_manager
