# ryzen_smu interprets a four-byte request as an SMN read.
# Never send the eight-byte register-write operation.
import os
import struct

path = "/sys/kernel/ryzen_smu_drv/smn"


def read_register(address):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_NOFOLLOW), "wb", buffering=0) as command:
        if command.write(struct.pack("<I", address)) != 4:
            raise OSError("SMN read request failed")
    with open(path, "rb", buffering=0) as result:
        return struct.unpack("<I", result.read(4))[0]


for channel in (0, 1):
    base = channel << 20
    if read_register(base | 0x50DF0) & (1 << 19):
        continue
    addresses = (base | 0x50204, base | 0x50208)
    values = [read_register(address) for address in addresses]
    if values == [read_register(address) for address in addresses]:
        print(channel, *values)
