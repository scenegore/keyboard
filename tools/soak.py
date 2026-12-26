"""Mixed load on the settings link with the chosen fixes (5). Stores nothing."""
import sys; sys.argv=["x","0"]
import fcntl,time
from collections import Counter
src=open("usb_fixes.py").read().split("SEC=")[0]; exec(src)
retry(0x74,5)
img=lambda: b"".join(bytes(retry(2,o&255,o>>8)[4:28]) for o in range(0,1192,24))[:1192]
a=img(); print("layout reads the same twice:",a==img(),"Esc,1,2:",a[34:40].hex(),"knob:",a[612:616].hex())
c=Counter(); t=time.time(); slow=0
MAC=930+7*32   # last macro, unused: write, read back, put back
n=0
while time.time()-t<40:
    n+=1; t1=time.time()
    try:
        if n%3==0:
            v=n&255; w=raw(3,MAC&255,MAC>>8,2,v,v^255); r=raw(2,MAC&255,MAC>>8); c["write ok" if w[3]==0 and r[4]==v and r[5]==v^255 else "write WRONG"]+=1
        else:
            r=raw(2,34,0); c["read ok" if r[3]==0 and r[4]==0x29 else "read WRONG"]+=1
    except OSError as e: c["no answer"]+=1
    slow=max(slow,time.time()-t1)
    if n%5==0: time.sleep((n%7)/1000)
retry(3,MAC&255,MAC>>8,2,0,0); print(dict(c),"slowest %.0f ms"%(slow*1000)); print("back as it was:",img()==a)
d=retry(0x74,0xff)[4:]; print("hangs",d[0],"fixes",d[5])
i=retry(1)[4:]; print("mode",i[1],"state",i[3],"battery",i[4],"firmware",i[12])
r=retry(0x73)[4:]; print("radio: count",r[0],"len",r[1],r[2:25].hex())
