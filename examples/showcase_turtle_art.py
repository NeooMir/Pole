#!/usr/bin/env python3
"""
Демонстрация возможностей Pole IDE: Исполнитель «Черепаха» (Векторная графика).
Показывает:
  - управление пером (pen_down, pen_up, clear, home);
  - построение геометрической мандалы из 12 повёрнутых шестиугольников;
  - рисование окантовочной 8-лучевой звезды вокруг орнамента.
"""

try:
    from pypole import turtle, print_to_pole, PoleConnectionError
except ImportError:
    from pole import turtle, print_to_pole, PoleConnectionError


def draw_polygon(sides: int, side_len: float) -> None:
    turn_angle = 360.0 / sides
    for _ in range(sides):
        turtle.forward(side_len)
        turtle.left(turn_angle)


def draw_turtle_showcase() -> None:
    print_to_pole("=== Демонстрация Черепахи: «Геометрическая мандала» ===")

    turtle.home()
    turtle.clear()
    turtle.pen_down()

    # 1. Мандала из 12 шестиугольников (поворот на 30° после каждого)
    petals = 12
    for _ in range(petals):
        draw_polygon(sides=6, side_len=45)
        turtle.left(360.0 / petals)

    # 2. Переходим без следа и рисуем внешнюю 8-лучевую звезду
    turtle.pen_up()
    turtle.home()
    turtle.forward(105)
    turtle.left(157.5)
    turtle.pen_down()

    for _ in range(8):
        turtle.forward(195)
        turtle.left(135)

    turtle.pen_up()
    state = turtle.home()
    msg = f"Рисунок завершён! Черепаха вернулась в ({state.x:.1f}, {state.y:.1f})."
    print(msg)
    print_to_pole(msg)


if __name__ == "__main__":
    try:
        draw_turtle_showcase()
    except PoleConnectionError as exc:
        print(f"[Ошибка подключения] Запустите Pole IDE перед запуском скрипта: {exc}")
