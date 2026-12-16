module Top (
  input  clock,
  input  reset_n,
  input  uart_rx,
  output uart_tx
);

  // Dock 的 KEY0 低电平有效且无外部上拉；FunBox 的 reset 为高有效，需反相接入。
  wire reset = ~reset_n;

  FunBox core (
    .clock(clock),
    .reset(reset),
    .io_baudCycles(16'(`CLOCK_HZ / 115200)),
    .io_uartRx(uart_rx),
    .io_uartTx(uart_tx)
  );

endmodule
