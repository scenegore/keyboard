"""settings.py save FILE | restore FILE | finder A|B|C|D|off | sides COL,ROW ...   (needs sudo; the lights shown by finder are not stored)"""
import json,sys
args=sys.argv[1:]; exec(open(__file__.rsplit("/",1)[0]+"/usb_fixes.py").read().split("SEC=")[0])
OLD=1192; CAPS=(3*17+0)*2; SIDE=1208
info=retry(1)[4:]; SIZE=info[13]|info[14]<<8
def image(): return b"".join(bytes(retry(2,o&255,o>>8)[4:28]) for o in range(0,SIZE,24))[:SIZE]
def write(at,data):
    for i in range(0,len(data),2):
        two=list(data[i:i+2]); o=at+i; r=retry(3,o&255,o>>8,len(two),*two); assert r[3]==0,(o,r[3])
def store(want):
    assert image()==want,"the keyboard misheard; nothing stored"
    q[0]=q[0]%250+1; fcntl.ioctl(fd,al66.SET(8),bytearray([8,q[0],4,0,0,0,0,0]))
    for _ in range(100):
        time.sleep(.05); b=bytearray(32); b[0]=9
        try: fcntl.ioctl(fd,al66.GET(32),b)
        except OSError: continue
        if b[1]==q[0]: assert b[3]==0; print("stored"); return
    sys.exit("no answer after storing")
KEYS=[0,0x3fff,0xbfff,0xafff,0xe7ff,0xe327]
CELLS=[(c,r) for r in range(6) for c in range(17) if not KEYS[r]>>c&1]
COLORS=dict(red=(255,0,0),green=(0,255,0),blue=(0,0,255),yellow=(255,180,0),purple=(200,0,255),cyan=(0,255,255),white=(255,255,255))
def names(i): k=list(COLORS); return k[i%7],k[i//7]
if args[0]=="save":
    json.dump(dict(version=1,light=list(info[8:12]),image=list(image())),open(args[1],"x")); print("saved",SIZE,"bytes; light",list(info[8:12]))
elif args[0]=="restore":
    f=json.load(open(args[1])); new=bytearray(image()); new[:len(f["image"])]=bytes(f["image"])
    if new[CAPS]==0x4d: new[CAPS]=0x39; print("End on Caps Lock was the old default: now Caps Lock")
    now=image(); [write(i,new[i:i+1]) for i in range(SIZE) if new[i]!=now[i]]
    assert retry(6,*f["light"])[3]==0; store(bytes(new))
elif args[0]=="finder":
    if args[1]=="off": retry(0x75,0); print("off; replug or restore to drop the test colours")
    else:
        if args[1]=="D":
            five=[x for x in CELLS if x[1]==5]; plan=dict(zip(five,list(COLORS)+["dark"])); print(plan)
            for c,r in CELLS: write(624+(r*17+c)*3,COLORS.get(plan.get((c,r)),(0,0,0)))
            retry(0x75,1); sys.exit()
        for i,(c,r) in enumerate(CELLS): write(624+(r*17+c)*3,COLORS["red" if r==0 else "green" if r==5 else "blue"] if args[1]=="C" else COLORS[names(i)["AB".index(args[1])]])
        retry(0x75,1); print("showing",args[1],len(CELLS),"lamps")
elif args[0]=="sides":
    for r in range(6): write(SIDE+r*4,sum(1<<int(a.split(",")[0]) for a in args[1:] if int(a.split(",")[1])==r).to_bytes(4,"little"))
    store(image())
if args[0]=="finder" and args[1]!="off": print({"/".join(names(i)):x for i,x in enumerate(CELLS)})
