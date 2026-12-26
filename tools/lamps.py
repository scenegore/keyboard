"""lamps.py COL-COL,ROW,R,G,B ... : lights only these lamps (raw values), nothing stored."""
import sys; args=sys.argv[1:]
exec(open(__file__.rsplit("/",1)[0]+"/usb_fixes.py").read().split("SEC=")[0])
K=[0,0x3fff,0xbfff,0xafff,0xe7ff,0xe327]; want={}
for a in args:
    cols,r,*rgb=a.split(","); x=cols.split("-")
    for c in range(int(x[0]),int(x[-1])+1): want[c,int(r)]=[int(v) for v in rgb]
n=0
for r in range(6):
    for c in range(17):
        if K[r]>>c&1: continue
        at=624+(r*17+c)*3; v=want.get((c,r),[0,0,0]); n+=any(v)
        for i in range(0,3,2):
            two=v[i:i+2]; assert retry(3,(at+i)&255,(at+i)>>8,len(two),*two)[3]==0
retry(0x75,1); print(n,"lamps lit")
