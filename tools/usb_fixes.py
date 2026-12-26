"""v7: which of the switchable USB fixes stops the lost answers? About a minute. Reads only; nothing is stored."""
from linklib import *
import fcntl,time,sys
from collections import Counter
def raw(cmd,*a):
    q[0]=q[0]%250+1
    fcntl.ioctl(fd,al66.SET(8),bytearray([8,q[0],cmd,*a]+[0]*(5-len(a))))
    for _ in range(100):
        r=bytearray(32); r[0]=9; fcntl.ioctl(fd,al66.GET(32),r)
        if r[1]==q[0]: return r
    return None
def retry(*a):
    for _ in range(8):
        try:
            r=raw(*a)
            if r: return r
        except OSError: pass
    sys.exit("the link is dead")
SEC=float(sys.argv[1]) if len(sys.argv)>1 else 6
total={}
for lap in range(2):
    for fix in (0,1,2,3,4,7):
        retry(0x74,fix); c=Counter(); t=time.time()
        while time.time()-t<SEC*.8:
            try: r=raw(2,34,0); c["ok" if r and r[3]==0 and r[4]==0x29 else "wrong"]+=1
            except OSError as e: c[e.errno]+=1
        d=retry(0x74,0xff)[4:]
        total.setdefault(fix,Counter()).update(c)
        print("fixes",fix,dict(c),"hangs",d[0],"USBIF1 %02x USBIF2 %02x EP0CON %02x stage %d"%tuple(d[1:5]),flush=True)
retry(0x74,4); print({k:dict(v) for k,v in total.items()})
