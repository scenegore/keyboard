"""radio_watch.py SECONDS: what the radio sends us besides key acknowledgements, and its link state. Reads only."""
import sys,time
exec(open(__file__.rsplit("/",1)[0]+"/usb_fixes.py").read().split("SEC=")[0])
end=time.time()+float(sys.argv[1]); last=None; t0=time.time()
while time.time()<end:
    r=retry(0x73); i=retry(1)[4:]
    now=(bytes(r[4:]).hex(' '),bytes(i[1:6]).hex(' '))
    if now!=last: print(f"{time.time()-t0:6.2f} raw {now[0]} | mode link state batt cable {now[1]}",flush=True); last=now
    time.sleep(.02)
t=retry(0x70); print('trace',bytes(t[4:]).hex(' '))
