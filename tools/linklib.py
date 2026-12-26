import al66,fcntl,time
fd=al66.keyboard(); q=[20]
def st(cmd,*a):
    q[0]=q[0]%250+1
    try: fcntl.ioctl(fd, al66.SET(8), bytearray([8,q[0],cmd,*a]+[0]*(5-len(a)))); return 1
    except OSError: return 0
def gt():
    r=bytearray(32); r[0]=9
    try: fcntl.ioctl(fd, al66.GET(32), r); return r
    except OSError: return None
def sure(cmd,*a):
    for _ in range(200):
        if st(cmd,*a):
            for _ in range(200):
                r=gt()
                if r and r[1]==q[0]: return r
                time.sleep(.003)
    raise SystemExit("never answered")
def rate(name,gap):
    g=0
    for _ in range(150): g+=gt() is not None; time.sleep(gap)
    s=0
    for _ in range(60): s+=st(1); time.sleep(gap+.005)
    print(f"{name}: GET {g}/150 ok, SET {s}/60 ok",flush=True)
