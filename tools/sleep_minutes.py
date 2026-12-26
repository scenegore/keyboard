"""sleep_minutes.py [N]: how often it slept since power-up, and the battery; with N, stores a new sleep time (0 is never)"""
import sys
new=sys.argv[1:]; sys.argv=[sys.argv[0],"save","/dev/null"]
exec(open(__file__.rsplit("/",1)[0]+"/usb_fixes.py").read().split("SEC=")[0])
import time
i=retry(1)[4:]; print("battery",i[4],"charging",i[17],"slept",i[18],"times; mode",i[1],"state",i[3])
if new:
    assert retry(3,1236&255,1236>>8,1,int(new[0]))[3]==0
    q[0]=q[0]%250+1; fcntl.ioctl(fd,al66.SET(8),bytearray([8,q[0],4,0,0,0,0,0]))
    for _ in range(100):
        time.sleep(.05); b=bytearray(32); b[0]=9
        try: fcntl.ioctl(fd,al66.GET(32),b)
        except OSError: continue
        if b[1]==q[0]: print("stored" if b[3]==0 else "not stored"); break
print("sleep after",retry(2,1236&255,1236>>8)[4],"min")
